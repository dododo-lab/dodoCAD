//! 돌출을 계산한 횟수와 2D 채움의 생략 정책. 계산 횟수는 세션 안에서만 보인다.

use super::*;
use dodo_core::dwg_io;

#[path = "../../../dodo-core/examples/export_dwg_sample.rs"]
mod fixture;

fn session(geometry: Vec<Geometry>) -> Session {
    let mut ed = Editor::default();
    ed.execute(Command::Draw { layer: None, geometry }).unwrap();
    let mut s = Session::new(1.0);
    s.set_viewport(800, 600, 1.0);
    s.open(ed.doc().clone(), false);
    s.extrude_calls = ExtrudeCalls::default();
    s
}

fn squares(n: usize) -> Vec<Geometry> {
    (0..n)
        .map(|i| {
            let at = Vec2::new((i % 20) as f64 * 10.0, (i / 20) as f64 * 10.0);
            Geometry::rect_from_corners(at, at + Vec2::splat(5.0))
        })
        .collect()
}

/// 첫 형상이 열린 선이라 전체로는 돌출할 수 없는 도면. 사각형의 ID는 2부터다.
fn broken(n: usize) -> Session {
    let open = Geometry::Line { a: Vec2::new(-50.0, 0.0), b: Vec2::new(-40.0, 0.0) };
    session([open].into_iter().chain(squares(n)).collect())
}

fn calls(s: &Session) -> (usize, usize) {
    (s.extrude_calls.whole, s.extrude_calls.selection)
}

/// 한 프레임을 그리고 2D 채움이 있는지 돌려준다.
fn filled(s: &mut Session) -> bool {
    s.with_frame(|f| match f {
        Frame::Plan(scene) => scene.profile.is_some(),
        _ => panic!("2D가 아님"),
    })
}

fn mesh_revision(s: &mut Session) -> Option<u64> {
    s.with_frame(|f| match f {
        Frame::Solid(scene) => Some(scene.mesh_revision),
        _ => None,
    })
}

#[test]
fn selection_changes_never_extrude_the_whole_again() {
    let mut s = broken(150);
    assert!(!filled(&mut s));
    assert_eq!(calls(&s), (1, 0), "선택이 없으면 빈 선택을 돌출하지 않는다");
    for i in 0..100 {
        s.editor.select([2 + i]);
        assert!(filled(&mut s) && filled(&mut s));
    }
    assert_eq!(calls(&s), (1, 100));
    // 선택도 실패하면 그 결과도 기억하고 전체의 이유를 알린다.
    let whole = s.export_stl().map(drop);
    assert!(whole.is_ok());
    s.editor.select([1]);
    for _ in 0..5 {
        assert!(!filled(&mut s));
    }
    assert_eq!(s.export_stl().unwrap_err().code, ErrorCode::InvalidProfile);
    assert_eq!(calls(&s), (1, 101));
}

#[test]
fn opened_dwg_extrudes_the_whole_once() {
    let source = fixture::sample(acadrust::types::DxfVersion::AC1032).unwrap();
    let data = acadrust::DwgWriter::write_to_vec(&source).unwrap();
    let mut ed = Editor::new(dwg_io::import(&data, "표본").unwrap().0);
    let layer = ed.doc().layers().iter().find(|l| l.extrudable && l.visible && !l.locked).unwrap().id;
    let far = Vec2::splat(5e3);
    let open = Geometry::Line { a: far, b: far + Vec2::X };
    ed.execute(Command::Draw { layer: Some(layer), geometry: [open].into_iter().chain(squares(100)).collect() })
        .unwrap();
    let ids: Vec<EntityId> = ed.doc().entities().map(|e| e.id).collect();
    let mut s = Session::new(1.0);
    s.set_viewport(800, 600, 1.0);
    s.open(ed.doc().clone(), false);
    s.extrude_calls = ExtrudeCalls::default();
    for &id in ids.iter().rev().take(100) {
        s.editor.select([id]);
        filled(&mut s);
    }
    assert_eq!(calls(&s), (1, 100));
}

#[test]
fn large_selections_skip_only_the_plan_fill() {
    let mut s = broken(300);
    s.editor.select(2..258);
    assert_eq!(s.editor.selection().len(), 256);
    assert!(filled(&mut s));
    assert_eq!(calls(&s), (1, 1));

    s.editor.select(2..259);
    assert!(!filled(&mut s), "이전 채움이 남지 않는다");
    assert_eq!((calls(&s), s.editor.selection().len()), ((1, 1), 257));
    // 생략은 실패가 아니므로 3D에서는 같은 선택을 모두 시도한다.
    s.set_view_mode("3d").unwrap();
    assert!(mesh_revision(&mut s).is_some());
    assert_eq!(calls(&s), (1, 2));
    s.set_view_mode("2d").unwrap();
    assert!(!filled(&mut s));
    assert!(s.export_stl().is_ok());
    assert_eq!(calls(&s), (1, 2));

    // 2D에 머문 채 내보내도 제한하지 않고, 뒤이은 채움은 여전히 생략한다.
    s.editor.select(2..302);
    assert!(s.export_stl().is_ok());
    assert!(!filled(&mut s));
    assert_eq!(calls(&s), (1, 3));
}

#[test]
fn valid_whole_ignores_the_selection() {
    let mut s = session(squares(30));
    s.set_view_mode("3d").unwrap();
    let revision = mesh_revision(&mut s);
    assert!(revision.is_some());
    for i in 1..=30 {
        s.editor.select([i]);
        assert_eq!(mesh_revision(&mut s), revision, "같은 메시는 GPU에 다시 올리지 않는다");
    }
    s.fit();
    s.set_view_mode("2d").unwrap();
    assert!(filled(&mut s));
    assert_eq!(calls(&s), (1, 0));
}

#[test]
fn every_document_change_invalidates_both_caches() {
    let mut s = broken(3);
    s.editor.select([2]);
    assert!(filled(&mut s));
    let mut seen = vec![s.computed_solid(SolidUse::Model).unwrap().revision];
    let mut expected = calls(&s);
    type Step = fn(&mut Session);
    let steps: [Step; 6] = [
        |s| s.submit_dimension("height", "25").unwrap(),
        |s| s.undo().unwrap(),
        // 되돌린 뒤 갈라진 편집. 이력의 깊이는 첫 단계와 같다.
        |s| s.submit_dimension("height", "40").unwrap(),
        |s| s.undo().unwrap(),
        |s| s.redo().unwrap(),
        // 이력 위치가 같은 다른 도면.
        |s| {
            let doc = s.doc().clone();
            s.open(doc, true);
        },
    ];
    for (i, step) in steps.into_iter().enumerate() {
        step(&mut s);
        assert!(s.computed_solid(SolidUse::PlanFill).is_none(), "{i}: 낡은 결과를 쓰지 않는다");
        s.editor.select([2]);
        assert!(filled(&mut s) && filled(&mut s));
        expected = (expected.0 + 1, expected.1 + 1);
        assert_eq!(calls(&s), expected, "{i}");
        let revision = s.computed_solid(SolidUse::Model).unwrap().revision;
        assert!(!seen.contains(&revision), "{i}");
        seen.push(revision);
    }
}

/// 요약은 모델을 만들 때 한 번만 재고, HUD 조회와 시점 변경은 모델을 다시 만들지 않는다.
#[test]
fn summary_is_measured_once_per_model() {
    let mut s = session(squares(3));
    s.set_view_mode("3d").unwrap();
    let revision = mesh_revision(&mut s);
    let summary = s.hud()["solidSummary"].clone();
    assert_eq!(summary["triangleCount"], 36);
    for (i, preset) in ["iso", "top", "front", "right"].into_iter().cycle().take(1_000).enumerate() {
        s.execute_action(&format!(r#"{{"action":"setView3D","preset":"{preset}"}}"#)).unwrap();
        s.orbit_px(Vec2::new(i as f64, 3.0));
        s.finish(Ok(())).unwrap();
        assert_eq!(s.hud()["solidSummary"], summary);
    }
    s.execute_action(r#"{"action":"setGridVisible","visible":false}"#).unwrap();
    s.set_grid_step(5.0).unwrap();
    assert_eq!((mesh_revision(&mut s), calls(&s)), (revision, (1, 0)));
    for h in 0..20 {
        let r = s.submit_dimension("height", &format!("{}", 30 + h));
        s.finish(r).unwrap();
        assert_eq!(s.hud()["solidSummary"]["heightMm"], f64::from(30 + h));
        s.hud();
    }
    assert_eq!(calls(&s), (21, 0));
}

/// 객체가 너무 많으면 2D에서는 계산하지 않고, 3D에서 만든 결과도 채움으로 꺼내 쓰지 않는다.
#[test]
fn crowded_plan_never_shows_a_fill() {
    let aux = (0..5_000).map(|i| Geometry::Line { a: Vec2::new(0.0, f64::from(i)), b: Vec2::new(1.0, f64::from(i)) });
    let mut s = session(squares(1).into_iter().chain(aux).collect());
    s.editor.execute(Command::SetEntityConstruction { ids: (2..=5_001).collect(), construction: true }).unwrap();
    assert!(!filled(&mut s));
    assert_eq!(calls(&s), (0, 0));
    s.set_view_mode("3d").unwrap();
    assert!(mesh_revision(&mut s).is_some());
    s.set_view_mode("2d").unwrap();
    assert!(!filled(&mut s));
    assert_eq!(calls(&s), (1, 0));
}
