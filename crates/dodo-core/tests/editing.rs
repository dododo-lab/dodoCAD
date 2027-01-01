use dodo_core::document::layers;
use dodo_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}
fn line(a: (f64, f64), b: (f64, f64)) -> Geometry {
    Geometry::Line { a: v(a.0, a.1), b: v(b.0, b.1) }
}
fn draw(ed: &mut Editor, g: Geometry) -> u64 {
    ed.execute(Command::Draw { layer: None, geometry: vec![g] }).unwrap()[0]
}
fn geo(ed: &Editor, id: u64) -> Geometry {
    ed.doc().entity(id).unwrap().geometry.clone()
}
fn poly(points: &[(f64, f64)], closed: bool) -> Geometry {
    Geometry::Polyline { vertices: points.iter().map(|p| PolyVertex::new(p.0, p.1, 0.0)).collect(), closed }
}
fn assert_line(g: &Geometry, a: (f64, f64), b: (f64, f64)) {
    let Geometry::Line { a: p, b: q } = g else { panic!("선이 아님: {g:?}") };
    assert!(p.distance(v(a.0, a.1)) < 1e-9 && q.distance(v(b.0, b.1)) < 1e-9, "{g:?}");
}

/// 이력은 최근 200건까지만 남고, 그 안에서는 정확히 되돌아간다.
#[test]
fn ten_thousand_edits_undo_redo() {
    let mut ed = Editor::new(sample::bracket());
    let mut oldest = ed.doc().clone();
    for i in 0..10_000u32 {
        if i == 9_800 {
            oldest = ed.doc().clone();
        }
        let f = f64::from(i);
        let last = ed.doc().entities().last().unwrap().id;
        let cmd = match i % 5 {
            0 | 1 => Command::Draw { layer: None, geometry: vec![line((f, 0.0), (f + 5.0, 7.0))] },
            2 => Command::Move { ids: vec![last], delta: v(1.0, -2.0) },
            3 => Command::Copy { ids: vec![last], delta: v(3.0, 3.0) },
            _ => Command::Delete { ids: vec![last] },
        };
        ed.execute(cmd).unwrap();
    }
    let end = ed.doc().clone();
    assert!(end.index_is_consistent());
    let mut undone = 0;
    while ed.undo() {
        undone += 1;
    }
    assert_eq!(undone, 200);
    assert!(ed.doc().same_content(&oldest) && ed.doc().index_is_consistent());
    assert_eq!(ed.history().position(), 9_800);
    while ed.redo() {}
    assert!(ed.doc().same_content(&end) && ed.doc().index_is_consistent());
}

#[test]
fn new_commit_clears_redo_and_failure_does_not() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, line((0.0, 0.0), (10.0, 0.0)));
    ed.execute(Command::Move { ids: vec![id], delta: v(1.0, 0.0) }).unwrap();
    ed.undo();
    let before = ed.doc().clone();
    // 여러 형상 중 하나라도 실패하면 전부 적용되지 않는다.
    assert!(ed.execute(Command::Move { ids: vec![id, 999], delta: v(5.0, 0.0) }).is_err());
    assert!(ed.execute(Command::Scale { ids: vec![id], center: v(0.0, 0.0), factor: 0.0 }).is_err());
    assert!(ed.doc().same_content(&before) && ed.history().can_redo());
    draw(&mut ed, line((0.0, 0.0), (0.0, 10.0)));
    assert!(!ed.history().can_redo());
}

#[test]
fn locked_and_hidden_layers_reject_edits() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, line((0.0, 0.0), (10.0, 0.0)));
    ed.select([id]);
    ed.execute(Command::SetLayerLocked { layer: layers::OUTLINE, locked: true }).unwrap();
    assert!(ed.selection().is_empty(), "잠그면 선택에서 빠져야 한다");
    let err = ed.execute(Command::Delete { ids: vec![id] }).unwrap_err();
    assert!(matches!(err, CadError::LayerLocked(_)));
    assert!(ed.execute(Command::Draw { layer: None, geometry: vec![line((0.0, 0.0), (1.0, 1.0))] }).is_err());
    ed.undo();
    ed.execute(Command::SetLayerVisible { layer: layers::OUTLINE, visible: false }).unwrap();
    assert!(ed.doc().hit_test(v(5.0, 0.0), 1.0).is_none());
    assert!(ed.execute(Command::Delete { ids: vec![id] }).is_err());
}

#[test]
fn transforms() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, line((1.0, 0.0), (3.0, 0.0)));
    ed.execute(Command::Rotate { ids: vec![id], center: v(1.0, 0.0), angle: FRAC_PI_2 }).unwrap();
    assert_line(&geo(&ed, id), (1.0, 0.0), (1.0, 2.0));
    ed.execute(Command::Scale { ids: vec![id], center: v(1.0, 0.0), factor: 3.0 }).unwrap();
    assert_line(&geo(&ed, id), (1.0, 0.0), (1.0, 6.0));
    let new =
        ed.execute(Command::Mirror { ids: vec![id], a: v(0.0, 0.0), b: v(0.0, 1.0), keep_original: true }).unwrap();
    assert_ne!(new[0], id);
    assert_line(&geo(&ed, new[0]), (-1.0, 0.0), (-1.0, 6.0));
}

#[test]
fn offsets() {
    let mut ed = Editor::default();
    let mut off = |g: Geometry, d: f64, side: (f64, f64)| {
        let id = draw(&mut ed, g);
        ed.execute(Command::Offset { id, distance: d, side: v(side.0, side.1) }).map(|ids| geo(&ed, ids[0]))
    };
    assert_line(&off(line((0.0, 0.0), (10.0, 0.0)), 2.0, (5.0, 9.0)).unwrap(), (0.0, 2.0), (10.0, 2.0));
    let circle = Geometry::Circle { center: v(0.0, 0.0), radius: 5.0 };
    assert_eq!(off(circle.clone(), 2.0, (1.0, 0.0)).unwrap(), Geometry::Circle { center: v(0.0, 0.0), radius: 3.0 });
    assert_eq!(off(circle.clone(), 2.0, (9.0, 0.0)).unwrap(), Geometry::Circle { center: v(0.0, 0.0), radius: 7.0 });
    assert!(off(circle, 6.0, (1.0, 0.0)).is_err());
    let area = |g: &Geometry| geom::path_area(&g.segments()).abs();
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    for mut p in [square.to_vec(), square.iter().rev().copied().collect()] {
        for _ in 0..4 {
            p.rotate_left(1);
            assert!((area(&off(poly(&p, true), 1.0, (5.0, 4.0)).unwrap()) - 64.0).abs() < 1e-9);
            // 꼭짓점 바깥쪽을 찍어도 바깥으로 옵셋한다.
            assert!((area(&off(poly(&p, true), 1.0, (12.0, 12.0)).unwrap()) - 144.0).abs() < 1e-9);
            assert!(off(poly(&p, true), 5.5, (5.0, 4.0)).is_err());
        }
    }
    let rect = Geometry::rect_from_corners(v(0.0, 0.0), v(10.0, 6.0));
    assert!((area(&off(rect, 1.0, (5.0, 2.0)).unwrap()) - 32.0).abs() < 1e-9);
}

#[test]
fn offset_slot_keeps_arcs() {
    let mut ed = Editor::new(sample::bracket());
    let slot = ed.doc().hit_test(v(0.0, 11.0), 0.5).unwrap();
    let id = ed.execute(Command::Offset { id: slot, distance: 3.0, side: v(0.0, 1.0) }).unwrap()[0];
    let area = geom::path_area(&geo(&ed, id).segments());
    assert!((area - (48.0 * 16.0 + PI * 64.0)).abs() < 1e-9);
}

#[test]
fn trims() {
    let mut ed = Editor::default();
    for x in [2.0, 8.0] {
        draw(&mut ed, line((x, -5.0), (x, 5.0)));
    }
    let id = draw(&mut ed, line((0.0, 0.0), (10.0, 0.0)));
    // 가운데를 자르면 둘로 나뉘고 원래 ID는 첫 조각에 남는다.
    let parts = ed.execute(Command::Trim { id, pick: v(5.0, 0.1) }).unwrap();
    assert_eq!(parts[0], id);
    assert_line(&geo(&ed, id), (0.0, 0.0), (2.0, 0.0));
    assert_line(&geo(&ed, parts[1]), (8.0, 0.0), (10.0, 0.0));
    ed.undo();
    ed.execute(Command::Trim { id, pick: v(1.0, 0.0) }).unwrap();
    assert_line(&geo(&ed, id), (2.0, 0.0), (10.0, 0.0));

    ed.execute(Command::Delete { ids: vec![id] }).unwrap();
    // 원은 이음매를 지나는 호 하나로 남아야 한다.
    let circle = draw(&mut ed, Geometry::Circle { center: v(8.0, 0.0), radius: 3.0 });
    ed.execute(Command::Trim { id: circle, pick: v(5.0, 0.0) }).unwrap();
    let Geometry::Arc { start, sweep, .. } = geo(&ed, circle) else { panic!() };
    assert!((sweep - PI).abs() < 1e-9 && (geom::norm_angle(start) - 1.5 * PI).abs() < 1e-9);

    let lonely = draw(&mut ed, line((100.0, 100.0), (110.0, 100.0)));
    let before = ed.doc().clone();
    assert!(ed.execute(Command::Trim { id: lonely, pick: v(105.0, 100.0) }).is_err());
    assert!(ed.doc().same_content(&before));
}

#[test]
fn trim_closed_polyline_opens_it() {
    let mut ed = Editor::default();
    draw(&mut ed, line((-5.0, 5.0), (15.0, 5.0)));
    let sq = draw(&mut ed, Geometry::rect_from_corners(v(0.0, 0.0), v(10.0, 10.0)));
    ed.execute(Command::Trim { id: sq, pick: v(5.0, 10.0) }).unwrap();
    let Geometry::Polyline { vertices, closed } = geo(&ed, sq) else { panic!() };
    assert!(!closed);
    let len: f64 = Geometry::Polyline { vertices, closed }.segments().iter().map(Seg::length).sum();
    assert!((len - 20.0).abs() < 1e-9);
}

#[test]
fn fillets() {
    let mut ed = Editor::default();
    // 교차 후 튀어나온 부분까지 정리한다.
    let a = draw(&mut ed, line((-3.0, 0.0), (20.0, 0.0)));
    let b = draw(&mut ed, line((0.0, 20.0), (0.0, -3.0)));
    let fillet =
        |radius| Command::Fillet { first: a, pick_first: v(10.0, 0.0), second: b, pick_second: v(0.0, 10.0), radius };
    assert!(ed.execute(fillet(25.0)).is_err());
    let ids = ed.execute(fillet(5.0)).unwrap();
    assert_line(&geo(&ed, a), (5.0, 0.0), (20.0, 0.0));
    assert_line(&geo(&ed, b), (0.0, 20.0), (0.0, 5.0));
    let arc = ids.into_iter().map(|i| geo(&ed, i)).find(|g| matches!(g, Geometry::Arc { .. })).unwrap();
    let Geometry::Arc { center, sweep, .. } = arc else { unreachable!() };
    assert!(center.distance(v(5.0, 5.0)) < 1e-9 && (sweep - FRAC_PI_2).abs() < 1e-9);
    ed.undo();
    assert_eq!(ed.doc().entities().len(), 2);

    let rect = draw(&mut ed, Geometry::rect_from_corners(v(0.0, 0.0), v(30.0, 20.0)));
    for (p, q) in [((15.0, 0.0), (30.0, 10.0)), ((0.0, 10.0), (15.0, 0.0))] {
        ed.execute(Command::Fillet {
            first: rect,
            pick_first: v(p.0, p.1),
            second: rect,
            pick_second: v(q.0, q.1),
            radius: 4.0,
        })
        .unwrap();
    }
    let area = geom::path_area(&geo(&ed, rect).segments());
    assert!((area - (600.0 - 2.0 * (16.0 - 4.0 * PI))).abs() < 1e-9, "{area}");
}

#[test]
fn height_drag_is_one_history_step() {
    let mut ed = Editor::default();
    for h in 1..=50 {
        ed.drag_height(f64::from(h)).unwrap();
    }
    assert!(ed.drag_height(0.0).is_err());
    assert_eq!(ed.doc().height_mm(), 50.0);
    assert!(ed.undo());
    assert_eq!(ed.doc().height_mm(), 18.0);
    assert!(!ed.history().can_undo());
}

#[test]
fn window_vs_crossing() {
    let doc = sample::bracket();
    let ids = |mode| doc.box_select(v(40.0, 10.0), v(90.0, 60.0), mode);
    let kinds = |ids: Vec<u64>| ids.into_iter().map(|i| doc.entity(i).unwrap().geometry.clone()).collect::<Vec<_>>();
    let window = kinds(ids(BoxMode::Window));
    let crossing = kinds(ids(BoxMode::Crossing));
    // Window: 홀 2개 원, 홀 중심선 2개, 지시선.
    assert_eq!(window.len(), 5);
    assert!(!window.iter().any(|g| matches!(g, Geometry::Polyline { .. })));
    assert!(crossing.len() > window.len());
    assert!(crossing.iter().any(|g| matches!(g, Geometry::Polyline { .. })));
    // 슬롯 내부는 테두리와 만나지 않으므로 선택되지 않는다.
    assert!(doc.box_select(v(5.0, 2.0), v(6.0, 3.0), BoxMode::Crossing).is_empty());
    assert_eq!(BoxMode::from_drag(10.0, 5.0), BoxMode::Crossing);
}

#[test]
fn add_layer_is_validated_and_undoable() {
    let mut ed = Editor::default();
    let start = ed.doc().clone();
    let id = ed.add_layer("  배관 ", "#c19aff").unwrap();
    let layer = ed.doc().layer(id).unwrap().clone();
    assert_eq!((layer.name.as_str(), layer.color_hex().as_str()), ("배관", "#C19AFF"));
    assert!(layer.visible && !layer.locked && start.layer(id).is_none());
    assert_eq!(ed.doc().active_layer(), Some(id));
    let added = ed.doc().clone();
    ed.undo();
    assert!(ed.doc().same_content(&start) && !ed.history().can_undo());
    ed.redo();
    assert!(ed.doc().same_content(&added));
    let position = ed.history().position();
    for (name, color) in
        [("", "#FFFFFF"), ("  ", "#FFFFFF"), ("배관", "#FFFFFF"), ("외곽 ", "#FFFFFF"), ("가\n나", "#FFFFFF")]
            .into_iter()
            .chain([("새", "FFFFFF"), ("새", "#FFF"), ("새", "#GGGGGG"), ("새", "#+12345"), ("새", "#흰색")])
    {
        assert!(ed.add_layer(name, color).is_err(), "{name:?} {color}");
    }
    assert!(ed.doc().same_content(&added) && ed.history().position() == position);
}

#[test]
fn delete_layer_moves_entities_and_restores() {
    let mut ed = Editor::new(sample::bracket());
    let before = ed.doc().clone();
    let ids = |d: &Document| d.entities().map(|e| e.id).collect::<Vec<_>>();
    let on = |d: &Document, layer| d.entities().filter(|e| e.layer == layer).count();
    let (outline, holes) = (on(&before, layers::OUTLINE), on(&before, layers::HOLES));

    // 비활성 레이어는 활성 레이어로 옮긴다.
    ed.delete_layer(layers::HOLES).unwrap();
    assert_eq!((on(ed.doc(), layers::OUTLINE), ed.doc().layers().len()), (outline + holes, 7));
    assert_eq!((ids(ed.doc()), ed.doc().active_layer()), (ids(&before), Some(layers::OUTLINE)));
    let after = ed.doc().clone();
    assert!(ed.undo());
    assert!(ed.doc().same_content(&before) && ed.doc().index_is_consistent() && !ed.history().can_undo());
    assert!(ed.redo());
    assert!(ed.doc().same_content(&after) && ed.doc().index_is_consistent());
    ed.undo();

    // 활성 레이어를 지우면 남은 기본 레이어, 없으면 첫 레이어로 옮기고 활성화한다. 대상의 잠금은 그대로다.
    ed.execute(Command::SetLayerLocked { layer: layers::OUTLINE, locked: true }).unwrap();
    ed.execute(Command::SetActiveLayer { layer: layers::CENTER }).unwrap();
    ed.delete_layer(layers::CENTER).unwrap();
    assert_eq!(ed.doc().active_layer(), Some(layers::OUTLINE));
    assert!(ed.doc().layer(layers::OUTLINE).unwrap().locked);
    ed.delete_layer(layers::OUTLINE).unwrap();
    assert_eq!(ed.doc().active_layer(), Some(layers::HOLES));

    while ed.doc().layers().len() > 1 {
        let last = ed.doc().layers().last().unwrap().id;
        ed.delete_layer(last).unwrap();
    }
    let single = ed.doc().clone();
    let position = ed.history().position();
    assert!(matches!(ed.delete_layer(single.layers()[0].id), Err(CadError::InvalidGeometry(_))));
    assert!(matches!(ed.delete_layer(77), Err(CadError::NotFound(_))));
    assert!(ed.doc().same_content(&single) && ed.history().position() == position);
    assert_eq!(ids(&single), ids(&before));
    while ed.undo() {}
    assert!(ed.doc().same_content(&before) && ed.doc().index_is_consistent());
}

/// 요청서의 기준값: 배율과 대칭이 반경·문자 높이·호 방향까지 옮긴다.
#[test]
fn scale_and_mirror_reference_values() {
    let mut ed = Editor::default();
    let text = Geometry::Text { position: v(4.0, 7.0), height: 2.0, rotation: 0.0, content: "가".into() };
    let circle = Geometry::Circle { center: v(4.0, 7.0), radius: 2.0 };
    let ids = ed.execute(Command::Draw { layer: None, geometry: vec![text, circle] }).unwrap();
    ed.execute(Command::Scale { ids: ids.clone(), center: v(2.0, 3.0), factor: 1.5 }).unwrap();
    assert_eq!(geo(&ed, ids[1]), Geometry::Circle { center: v(5.0, 9.0), radius: 3.0 });
    assert!(matches!(geo(&ed, ids[0]), Geometry::Text { position, height: 3.0, .. } if position == v(5.0, 9.0)));

    let arc = draw(&mut ed, Geometry::Arc { center: v(5.0, 7.0), radius: 2.0, start: 0.0, sweep: FRAC_PI_2 });
    let closed = Geometry::Polyline {
        vertices: vec![PolyVertex::new(5.0, 7.0, 0.5), PolyVertex::new(9.0, 7.0, 0.0), PolyVertex::new(9.0, 12.0, 0.0)],
        closed: true,
    };
    let ring = draw(&mut ed, closed.clone());
    let mirror = Command::Mirror { ids: vec![arc, ring], a: v(2.0, 0.0), b: v(2.0, 5.0), keep_original: false };
    let n = ed.doc().entities().len();
    ed.execute(mirror).unwrap();
    assert_eq!(ed.doc().entities().len(), n);
    let Geometry::Arc { center, start, sweep, .. } = geo(&ed, arc) else { panic!() };
    assert!(center.distance(v(-1.0, 7.0)) < 1e-12);
    assert!((geom::norm_angle(start) - FRAC_PI_2).abs() < 1e-9 && (sweep - FRAC_PI_2).abs() < 1e-9);
    let mirrored = geo(&ed, ring);
    let area = |g: &Geometry| geom::path_area(&g.segments());
    assert!(mirrored.is_closed() && (area(&mirrored) + area(&closed)).abs() < 1e-9);
}

fn arc(center: (f64, f64), radius: f64, start: f64, sweep: f64) -> Geometry {
    Geometry::Arc { center: v(center.0, center.1), radius, start, sweep }
}

/// 한 번의 명령이 이력 한 칸이고 undo·redo가 ID와 좌표까지 되살리는지 확인하고 바뀐 ID를 돌려준다.
fn one_step(ed: &mut Editor, command: Command) -> Vec<u64> {
    let (before, position) = (ed.doc().clone(), ed.history().position());
    let ids = ed.execute(command.clone()).unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(!ids.is_empty(), "{command:?}");
    let after = ed.doc().clone();
    assert!(ed.undo());
    assert!(ed.doc().same_content(&before) && ed.doc().index_is_consistent(), "{command:?}");
    assert_eq!(ed.history().position(), position);
    assert!(ed.redo());
    assert!(ed.doc().same_content(&after) && ed.doc().index_is_consistent(), "{command:?}");
    ids
}

/// 거절된 명령은 문서·선택·이력·redo를 바꾸지 않는다. 확인용 redo 한 칸을 만들어 두고 검사한다.
fn rejected(ed: &mut Editor, command: Command) -> String {
    draw(ed, line((9e3, 9e3), (9e3, 9.1e3)));
    ed.undo();
    let (before, selection) = (ed.doc().clone(), ed.selection().to_vec());
    let position = ed.history().position();
    let error = ed.execute(command.clone()).expect_err(&format!("{command:?}"));
    assert!(ed.doc().same_content(&before) && ed.doc().index_is_consistent());
    assert_eq!((ed.selection(), ed.history().position()), (&selection[..], position));
    assert!(ed.history().can_redo(), "{command:?}");
    error.to_string()
}

#[test]
fn extends_line_to_the_nearest_boundary() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, line((0.0, 0.0), (10.0, 0.0)));
    for x in [40.0, 25.0, -7.0] {
        draw(&mut ed, line((x, -5.0), (x, 5.0)));
    }
    // 반직선이 지나지 않는 짧은 선은 경계가 아니다.
    draw(&mut ed, line((15.0, 1.0), (15.0, 5.0)));
    one_step(&mut ed, Command::Extend { id, pick: v(9.0, 0.0) });
    assert_line(&geo(&ed, id), (0.0, 0.0), (25.0, 0.0));
    // 이미 닿은 경계는 건너뛰고 다음 경계까지 간다.
    one_step(&mut ed, Command::Extend { id, pick: v(25.0, 0.0) });
    assert_line(&geo(&ed, id), (0.0, 0.0), (40.0, 0.0));
    one_step(&mut ed, Command::Extend { id, pick: v(1.0, 0.0) });
    assert_line(&geo(&ed, id), (-7.0, 0.0), (40.0, 0.0));
    let error = rejected(&mut ed, Command::Extend { id, pick: v(40.0, 0.0) });
    assert_eq!(error, "연장할 방향에 경계가 없습니다");
}

#[test]
fn extend_respects_layers_and_kinds() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, line((0.0, 0.0), (10.0, 0.0)));
    let on = |ed: &mut Editor, layer, g| {
        ed.execute(Command::Draw { layer: Some(layer), geometry: vec![g] }).unwrap();
    };
    on(&mut ed, layers::HIDDEN, line((15.0, -5.0), (15.0, 5.0)));
    on(&mut ed, layers::CENTER, Geometry::Circle { center: v(30.0, 0.0), radius: 5.0 });
    ed.execute(Command::SetLayerVisible { layer: layers::HIDDEN, visible: false }).unwrap();
    ed.execute(Command::SetLayerLocked { layer: layers::CENTER, locked: true }).unwrap();
    // 치수와 문자는 경계가 아니다.
    let text = Geometry::Text { position: v(18.0, -1.0), height: 2.0, rotation: 0.0, content: "가".into() };
    let note = draw(&mut ed, text);
    one_step(&mut ed, Command::Extend { id, pick: v(10.0, 0.0) });
    assert_line(&geo(&ed, id), (0.0, 0.0), (25.0, 0.0));

    let circle = draw(&mut ed, Geometry::Circle { center: v(0.0, 50.0), radius: 5.0 });
    let square = draw(&mut ed, poly(&[(0.0, 80.0), (5.0, 80.0), (5.0, 85.0)], true));
    for id in [circle, square, note] {
        rejected(&mut ed, Command::Extend { id, pick: v(0.0, 0.0) });
    }
    rejected(&mut ed, Command::Extend { id: 999, pick: v(0.0, 0.0) });
    ed.execute(Command::SetLayerLocked { layer: layers::OUTLINE, locked: true }).unwrap();
    let before = ed.doc().clone();
    assert!(matches!(ed.execute(Command::Extend { id, pick: v(25.0, 0.0) }), Err(CadError::LayerLocked(_))));
    assert!(ed.doc().same_content(&before));
}

#[test]
fn extends_arcs_along_the_circle() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, arc((0.0, 0.0), 10.0, 0.0, FRAC_PI_2));
    let west = draw(&mut ed, line((-20.0, 0.0), (-5.0, 0.0)));
    let south = draw(&mut ed, line((0.0, -20.0), (0.0, -5.0)));
    one_step(&mut ed, Command::Extend { id, pick: v(0.0, 10.0) });
    let Geometry::Arc { start, sweep, .. } = geo(&ed, id) else { panic!() };
    assert!(start.abs() < 1e-12 && (sweep - PI).abs() < 1e-9);
    ed.undo();
    one_step(&mut ed, Command::Extend { id, pick: v(10.0, 0.0) });
    let Geometry::Arc { start, sweep, .. } = geo(&ed, id) else { panic!() };
    assert!((geom::norm_angle(start) - 1.5 * PI).abs() < 1e-9 && (sweep - PI).abs() < 1e-9);
    ed.undo();
    // 남은 경계가 자기 몸통에만 있으면 한 바퀴를 넘으므로 거절한다.
    ed.execute(Command::Delete { ids: vec![west, south] }).unwrap();
    draw(&mut ed, line((5.0, 5.0), (15.0, 15.0)));
    let error = rejected(&mut ed, Command::Extend { id, pick: v(0.0, 10.0) });
    assert!(error.contains("한 바퀴"), "{error}");
}

#[test]
fn extends_only_the_end_segment_of_a_polyline() {
    let mut ed = Editor::default();
    let vertices =
        vec![PolyVertex::new(0.0, 0.0, 0.0), PolyVertex::new(10.0, 0.0, 0.0), PolyVertex::new(10.0, 10.0, 0.0)];
    let id = draw(&mut ed, Geometry::Polyline { vertices, closed: false });
    draw(&mut ed, line((0.0, 30.0), (20.0, 30.0)));
    draw(&mut ed, line((-5.0, -5.0), (-5.0, 5.0)));
    one_step(&mut ed, Command::Extend { id, pick: v(10.0, 9.0) });
    one_step(&mut ed, Command::Extend { id, pick: v(1.0, 0.0) });
    assert_eq!(geo(&ed, id), poly(&[(-5.0, 0.0), (10.0, 0.0), (10.0, 30.0)], false));

    // 반원 구간은 같은 원을 따라가며 bulge를 다시 구한다. 양 끝과 두 진행 방향을 모두 본다.
    for sign in [1.0, -1.0] {
        let quarter = (PI / 8.0).tan() * sign;
        for at_start in [false, true] {
            let mut ed = Editor::default();
            let (arc_end, tail) = (v(0.0, 10.0 * sign), v(30.0, 0.0));
            // 끝에서 늘일 때는 꼬리→(10,0)→호, 처음에서 늘일 때는 그 역순.
            let mut vertices = vec![
                PolyVertex { point: tail, bulge: 0.0 },
                PolyVertex::new(10.0, 0.0, quarter),
                PolyVertex { point: arc_end, bulge: 0.0 },
            ];
            if at_start {
                vertices.reverse();
                vertices[0].bulge = -quarter;
                vertices[1].bulge = 0.0;
            }
            let id = draw(&mut ed, Geometry::Polyline { vertices, closed: false });
            draw(&mut ed, line((-20.0, 0.0), (-5.0, 0.0)));
            one_step(&mut ed, Command::Extend { id, pick: arc_end });
            let Geometry::Polyline { vertices, closed: false } = geo(&ed, id) else { panic!() };
            let (end, bulge) =
                if at_start { (vertices[0].point, -vertices[0].bulge) } else { (vertices[2].point, vertices[1].bulge) };
            assert!(end.distance(v(-10.0, 0.0)) < 1e-9 && (bulge - sign).abs() < 1e-9, "{vertices:?}");
            assert_eq!(if at_start { vertices[2].point } else { vertices[0].point }, tail);
        }
    }
}

#[test]
fn chamfers() {
    let mut ed = Editor::default();
    ed.execute(Command::SetActiveLayer { layer: layers::CENTER }).unwrap();
    let a = draw(&mut ed, line((-3.0, 0.0), (20.0, 0.0)));
    ed.execute(Command::SetEntityConstruction { ids: vec![a], construction: true }).unwrap();
    ed.execute(Command::SetActiveLayer { layer: layers::OUTLINE }).unwrap();
    let b = draw(&mut ed, line((0.0, 20.0), (0.0, 4.0)));
    let far = draw(&mut ed, line((0.0, 50.0), (20.0, 50.0)));
    let circle = draw(&mut ed, Geometry::Circle { center: v(50.0, 50.0), radius: 3.0 });
    let cmd = |second, distance| Command::Chamfer {
        first: a,
        pick_first: v(10.0, 0.0),
        second,
        pick_second: v(0.0, 10.0),
        distance,
    };
    let ids = one_step(&mut ed, cmd(b, 5.0));
    assert_line(&geo(&ed, a), (5.0, 0.0), (20.0, 0.0));
    assert_line(&geo(&ed, b), (0.0, 20.0), (0.0, 5.0));
    let link = ed.doc().entity(*ids.iter().find(|i| ![a, b].contains(i)).unwrap()).unwrap();
    assert_line(&link.geometry, (5.0, 0.0), (0.0, 5.0));
    assert_eq!((link.layer, link.construction), (layers::CENTER, true), "첫 선의 속성을 따른다");
    ed.undo();

    // 0이면 교점만 공유하고 선을 더하지 않는다. 이미 만난 모서리는 바뀐 것이 없다.
    let count = ed.doc().entities().len();
    one_step(&mut ed, cmd(b, 0.0));
    assert_line(&geo(&ed, a), (0.0, 0.0), (20.0, 0.0));
    assert_line(&geo(&ed, b), (0.0, 20.0), (0.0, 0.0));
    assert_eq!(ed.doc().entities().len(), count);
    let position = ed.history().position();
    assert!(ed.execute(cmd(b, 0.0)).unwrap().is_empty());
    assert_eq!(ed.history().position(), position);

    assert_eq!(rejected(&mut ed, cmd(b, 25.0)), "선 길이보다 짧은 거리를 입력하세요");
    assert_eq!(rejected(&mut ed, cmd(b, 20.0)), "선 길이보다 짧은 거리를 입력하세요");
    assert_eq!(rejected(&mut ed, cmd(b, -1.0)), "모따기 거리는 0 이상이어야 합니다");
    assert!(rejected(&mut ed, cmd(far, 5.0)).contains("평행"));
    for (second, distance) in [(a, 5.0), (circle, 5.0), (b, f64::NAN), (b, f64::INFINITY), (b, 1e-9), (999, 5.0)] {
        rejected(&mut ed, cmd(second, distance));
    }
}

#[test]
fn bulk_properties_are_atomic() {
    let mut ed = Editor::default();
    let a = draw(&mut ed, line((0.0, 0.0), (10.0, 0.0)));
    let b = ed.execute(Command::Draw { layer: Some(layers::HOLES), geometry: vec![line((0.0, 5.0), (9.0, 5.0))] });
    let b = b.unwrap()[0];
    let c = ed.execute(Command::Draw { layer: Some(layers::CENTER), geometry: vec![line((0.0, 9.0), (9.0, 9.0))] });
    let c = c.unwrap()[0];
    ed.select([a, b]);
    let to = |ids: &[u64], layer| Command::SetEntityLayer { ids: ids.to_vec(), layer };
    let aux = |ids: &[u64], construction| Command::SetEntityConstruction { ids: ids.to_vec(), construction };
    let state = |ed: &Editor, id| ed.doc().entity(id).map(|e| (e.layer, e.construction)).unwrap();

    // 이미 그 상태인 형상은 빼고 바뀐 것만 기록하며, 중복 ID는 한 번만 센다.
    assert_eq!(one_step(&mut ed, to(&[b, a, a], layers::HOLES)), [a]);
    assert_eq!((state(&ed, a), state(&ed, b)), ((layers::HOLES, false), (layers::HOLES, false)));
    assert_eq!((ed.doc().active_layer(), ed.selection()), (Some(layers::OUTLINE), &[a, b][..]));
    assert_eq!(one_step(&mut ed, aux(&[a], true)), [a]);
    assert_eq!(one_step(&mut ed, aux(&[a, b], true)), [b]);
    assert_eq!(one_step(&mut ed, aux(&[a, b], false)), [a, b]);

    // 같은 값은 이력도 redo도 건드리지 않는다.
    ed.undo();
    let position = ed.history().position();
    for same in [to(&[a, b], layers::HOLES), aux(&[a, b], true)] {
        assert!(ed.execute(same).unwrap().is_empty());
        assert!(ed.history().can_redo() && ed.history().position() == position);
    }

    ed.execute(Command::SetLayerLocked { layer: layers::CENTER, locked: true }).unwrap();
    ed.execute(Command::SetLayerVisible { layer: layers::NOTE, visible: false }).unwrap();
    for bad in [
        to(&[a, b, c], layers::OUTLINE),
        aux(&[a, b, c], false),
        to(&[a], layers::CENTER),
        to(&[a], layers::NOTE),
        to(&[a], 77),
        to(&[a, 999], layers::OUTLINE),
        to(&[], layers::OUTLINE),
        aux(&[], true),
    ] {
        rejected(&mut ed, bad);
    }
}

#[test]
fn rectangular_arrays() {
    let mut ed = Editor::default();
    ed.execute(Command::SetActiveLayer { layer: layers::HOLES }).unwrap();
    let a = draw(&mut ed, line((0.0, 0.0), (5.0, 0.0)));
    let note = Geometry::Text { position: v(1.0, 1.0), height: 2.0, rotation: 0.3, content: "가\n나".into() };
    let b = draw(&mut ed, note);
    ed.execute(Command::SetEntityConstruction { ids: vec![a], construction: true }).unwrap();
    ed.execute(Command::SetActiveLayer { layer: layers::OUTLINE }).unwrap();
    ed.select([a, b]);
    let cmd = |ids: &[u64], rows, cols, dx, dy| Command::RectangularArray { ids: ids.to_vec(), rows, cols, dx, dy };
    let ids = one_step(&mut ed, cmd(&[a, b, a], 2, 3, 20.0, -10.0));
    assert_eq!((ids.len(), ed.selection()), (10, &[a, b][..]), "원본 선택을 유지한다");
    let starts: Vec<Vec2> = ids.iter().step_by(2).map(|&i| geo(&ed, i).segments()[0].start()).collect();
    assert_eq!(starts, [v(20.0, 0.0), v(40.0, 0.0), v(0.0, -10.0), v(20.0, -10.0), v(40.0, -10.0)]);
    let copy = |i: usize| ed.doc().entity(ids[i]).unwrap();
    assert_eq!((copy(0).layer, copy(0).construction, copy(1).construction), (layers::HOLES, true, false));
    assert!(matches!(&copy(1).geometry, Geometry::Text { content, height: 2.0, .. } if content == "가\n나"));
    ed.undo();

    // 반복하지 않는 축의 간격은 0이어도 된다.
    assert_eq!(one_step(&mut ed, cmd(&[a], 1, 2, 5.0, 0.0)).len(), 1);
    for (rows, cols, dx, dy) in [
        (1, 1, 5.0, 5.0),
        (0, 3, 5.0, 5.0),
        (3, 0, 5.0, 5.0),
        (1, 2, 0.0, 5.0),
        (2, 1, 5.0, 0.0),
        (2, 2, f64::NAN, 5.0),
        (1, 2, 5.0, f64::INFINITY),
        (1, 3, 9e8, 0.0),
    ] {
        rejected(&mut ed, cmd(&[a], rows, cols, dx, dy));
    }
    rejected(&mut ed, cmd(&[], 2, 2, 5.0, 5.0));
    rejected(&mut ed, cmd(&[a, 999], 2, 2, 5.0, 5.0));
}

/// 상한은 추가되는 객체 수로 세고, 곱이 넘쳐도 같은 오류다.
#[test]
fn array_copies_are_limited() {
    let mut ed = Editor::default();
    let a = draw(&mut ed, line((0.0, 0.0), (5.0, 0.0)));
    let b = draw(&mut ed, line((0.0, 1.0), (5.0, 1.0)));
    let rect = |ids: &[u64], rows, cols| Command::RectangularArray { ids: ids.to_vec(), rows, cols, dx: 6.0, dy: 3.0 };
    let polar = |ids: &[u64], count| Command::PolarArray {
        ids: ids.to_vec(),
        center: v(100.0, 0.0),
        count,
        angle: TAU,
        rotate_items: true,
    };
    for ok in [rect(&[a], 1, 501), rect(&[a, b], 1, 251), polar(&[a], 501), polar(&[a, b], 251)] {
        assert_eq!(one_step(&mut ed, ok).len(), 500);
        ed.undo();
    }
    for bad in [
        rect(&[a], 1, 502),
        rect(&[a, b], 1, 252),
        rect(&[a], usize::MAX, 2),
        rect(&[a, b], 1, usize::MAX),
        polar(&[a], 502),
        polar(&[a, b], 252),
        polar(&[a, b], usize::MAX),
    ] {
        assert_eq!(rejected(&mut ed, bad), "사본은 최대 500개까지 만들 수 있습니다. 개수를 줄이세요.");
    }
}

#[test]
fn polar_arrays() {
    let mut ed = Editor::default();
    let a = draw(&mut ed, line((10.0, 0.0), (20.0, 0.0)));
    let b = draw(&mut ed, line((10.0, 2.0), (20.0, 2.0)));
    ed.select([a]);
    let cmd = |ids: &[u64], center: (f64, f64), count, angle, rotate_items| Command::PolarArray {
        ids: ids.to_vec(),
        center: v(center.0, center.1),
        count,
        angle,
        rotate_items,
    };
    // 한 바퀴는 방향과 관계없이 마지막 세트가 원본과 겹치지 않는다. 도에서 바꾼 360°도 한 바퀴다.
    for (angle, y) in [(TAU, 10.0), (-TAU, -10.0), (360f64.to_radians(), 10.0)] {
        let ids = one_step(&mut ed, cmd(&[a], (0.0, 0.0), 4, angle, true));
        assert_eq!((ids.len(), ed.selection()), (3, &[a][..]));
        assert_line(&geo(&ed, ids[0]), (0.0, y), (0.0, 2.0 * y));
        assert_line(&geo(&ed, ids[1]), (-10.0, 0.0), (-20.0, 0.0));
        assert_line(&geo(&ed, ids[2]), (0.0, -y), (0.0, -2.0 * y));
        ed.undo();
    }
    // 부분 호는 끝 각도를 포함한다.
    let ids = one_step(&mut ed, cmd(&[a], (0.0, 0.0), 3, PI, true));
    assert_line(&geo(&ed, ids[0]), (0.0, 10.0), (0.0, 20.0));
    assert_line(&geo(&ed, ids[1]), (-10.0, 0.0), (-20.0, 0.0));
    ed.undo();
    // 끄면 세트의 방향과 내부 배치를 유지한 채 경계 중심만 돈다.
    let ids = one_step(&mut ed, cmd(&[a, b], (0.0, 1.0), 2, PI, false));
    assert_line(&geo(&ed, ids[0]), (-20.0, 0.0), (-10.0, 0.0));
    assert_line(&geo(&ed, ids[1]), (-20.0, 2.0), (-10.0, 2.0));
    ed.undo();

    assert!(rejected(&mut ed, cmd(&[a, b], (15.0, 1.0), 4, TAU, false)).contains("중심"));
    assert_eq!(one_step(&mut ed, cmd(&[a, b], (15.0, 1.0), 4, TAU, true)).len(), 6);
    for (count, angle) in [(1, TAU), (0, TAU), (3, 0.0), (3, 6.3), (3, -6.3), (3, f64::NAN), (3, f64::INFINITY)] {
        rejected(&mut ed, cmd(&[a], (0.0, 0.0), count, angle, true));
    }
    rejected(&mut ed, cmd(&[a], (f64::NAN, 0.0), 3, PI, true));
    rejected(&mut ed, cmd(&[], (0.0, 0.0), 3, PI, true));
}

/// 만료된 이력의 번호가 바닥 위치가 되고, 이후의 분기와 병합도 번호를 다시 쓰지 않는다.
#[test]
fn history_expires_after_two_hundred_steps() {
    let mut ed = Editor::default();
    let mut states = vec![ed.doc().clone()];
    for i in 1..=201u32 {
        draw(&mut ed, line((f64::from(i), 0.0), (f64::from(i), 5.0)));
        assert_eq!(ed.history().position(), u64::from(i));
        states.push(ed.doc().clone());
    }
    let mut undone = 0;
    while ed.undo() {
        undone += 1;
        assert!(ed.doc().same_content(&states[201 - undone]));
        assert_eq!(ed.history().position(), 201 - undone as u64);
    }
    assert_eq!((undone, ed.history().position()), (200, 1));
    assert!(ed.redo());
    assert_eq!(ed.history().position(), 2);
    // 실패와 같은 값은 redo를 남기고, 새 커밋만 분기를 지운다.
    assert!(ed.execute(Command::Delete { ids: vec![999] }).is_err());
    ed.execute(Command::SetHeight { mm: 18.0 }).unwrap();
    assert!(ed.history().can_redo() && ed.history().position() == 2);
    ed.drag_height(20.0).unwrap();
    assert_eq!((ed.history().position(), ed.history().can_redo()), (202, false));
    // 병합은 칸을 늘리지 않고 번호만 새로 받는다.
    ed.drag_height(21.0).unwrap();
    assert_eq!(ed.history().position(), 203);
    assert!(ed.undo());
    assert_eq!((ed.history().position(), ed.doc().height_mm()), (2, 18.0));
    assert!(ed.undo() && !ed.undo());
    assert!(ed.doc().same_content(&states[1]) && ed.doc().index_is_consistent());
    assert_eq!(ed.history().position(), 1);
}

fn corner_cmd(tool: &str, id: u64, a: (f64, f64), b: (f64, f64), size: f64) -> Command {
    let (pick_first, pick_second) = (v(a.0, a.1), v(b.0, b.1));
    match tool {
        "chamfer" => Command::Chamfer { first: id, pick_first, second: id, pick_second, distance: size },
        _ => Command::Fillet { first: id, pick_first, second: id, pick_second, radius: size },
    }
}
fn assert_points(g: &Geometry, expected: &[(f64, f64)]) {
    let Geometry::Polyline { vertices, closed: true } = g else { panic!("닫힌 폴리선이 아님: {g:?}") };
    assert_eq!(vertices.len(), expected.len(), "{g:?}");
    for (p, &(x, y)) in vertices.iter().zip(expected) {
        assert!(p.point.distance(v(x, y)) < 1e-9 && p.bulge == 0.0, "{g:?}");
    }
}

#[test]
fn chamfers_rectangle_corner_in_place() {
    let mut ed = Editor::default();
    ed.execute(Command::SetActiveLayer { layer: layers::CENTER }).unwrap();
    let id = draw(&mut ed, Geometry::rect_from_corners(v(0.0, 0.0), v(40.0, 20.0)));
    ed.execute(Command::SetEntityConstruction { ids: vec![id], construction: true }).unwrap();
    let (bottom, right, left) = ((30.0, 0.0), (40.0, 12.0), (0.0, 12.0));
    // 선택 순서와 관계없이 같은 결과다.
    for (a, b) in [(bottom, right), (right, bottom)] {
        assert_eq!(one_step(&mut ed, corner_cmd("chamfer", id, a, b, 5.0)), [id]);
        assert_points(&geo(&ed, id), &[(0.0, 0.0), (35.0, 0.0), (40.0, 5.0), (40.0, 20.0), (0.0, 20.0)]);
        let e = ed.doc().entity(id).unwrap();
        assert_eq!((e.layer, e.construction, ed.doc().entities().len()), (layers::CENTER, true, 1));
        ed.undo();
        assert!(matches!(geo(&ed, id), Geometry::Rectangle { .. }), "되돌리면 객체 종류도 돌아온다");
    }
    // 마지막 변에서 첫 변으로 이어지는 모서리.
    for (a, b) in [(left, bottom), (bottom, left)] {
        one_step(&mut ed, corner_cmd("chamfer", id, a, b, 5.0));
        assert_points(&geo(&ed, id), &[(0.0, 5.0), (5.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)]);
        ed.undo();
    }
    // 0은 검사만 하고 아무것도 바꾸지 않는다.
    let (before, position) = (geo(&ed, id), ed.history().position());
    assert!(ed.execute(corner_cmd("chamfer", id, bottom, right, 0.0)).unwrap().is_empty());
    assert_eq!((geo(&ed, id), ed.history().position()), (before, position));

    let adjacent = "이웃한 두 직선 변을 선택하세요";
    for (size, reason) in [
        (20.0, "선 길이보다 짧은 거리를 입력하세요"),
        (25.0, "선 길이보다 짧은 거리를 입력하세요"),
        (-1.0, "모따기 거리는 0 이상이어야 합니다"),
        (f64::NAN, "모따기 거리는 0 이상이어야 합니다"),
        (f64::INFINITY, "모따기 거리는 0 이상이어야 합니다"),
    ] {
        assert_eq!(rejected(&mut ed, corner_cmd("chamfer", id, bottom, right, size)), reason);
    }
    for size in [0.0, 5.0] {
        for (a, b) in [(bottom, (30.0, 20.0)), (left, right), (bottom, (10.0, 0.0)), (bottom, (f64::NAN, 0.0))] {
            assert_eq!(rejected(&mut ed, corner_cmd("chamfer", id, a, b, size)), adjacent, "{a:?} {b:?}");
        }
    }
    rejected(&mut ed, corner_cmd("chamfer", id, bottom, right, 1e-9));
    for (size, reason) in [(0.0, "반지름은 0보다 커야 합니다"), (20.0, "반지름을 줄이세요")] {
        assert_eq!(rejected(&mut ed, corner_cmd("fillet", id, bottom, right, size)), reason);
    }
    ed.execute(Command::SetActiveLayer { layer: layers::OUTLINE }).unwrap();
    ed.execute(Command::SetLayerLocked { layer: layers::CENTER, locked: true }).unwrap();
    rejected(&mut ed, corner_cmd("chamfer", id, bottom, right, 5.0));
}

#[test]
fn chamfers_rotated_rectangle() {
    let rect = Geometry::Rectangle { center: v(100.0, -50.0), width: 40.0, height: 20.0, rotation: 0.7 };
    let segs = rect.segments();
    for i in 0..4 {
        let (e, f) = (segs[i], segs[(i + 1) % 4]);
        let g = edit::chamfer_corner(&rect, f.point_at(0.5), e.point_at(0.5), 5.0).unwrap();
        g.validate().unwrap();
        let area = geom::path_area(&g.segments());
        assert!((area - (800.0 - 12.5)).abs() < 1e-9, "{area}");
        let Geometry::Polyline { vertices, closed: true } = g else { panic!() };
        let near = vertices.iter().filter(|p| (p.point.distance(e.end()) - 5.0).abs() < 1e-9).count();
        assert_eq!((vertices.len(), near), (5, 2));
    }
}

/// 고르지 않은 호의 bulge·방향·열림을 그대로 두고, 곡선을 짚으면 옆의 직선으로 대신하지 않는다.
#[test]
fn outline_corners_keep_the_rest_of_the_path() {
    let vertices = vec![
        PolyVertex::new(0.0, 0.0, 0.0),
        PolyVertex::new(30.0, 0.0, 0.0),
        PolyVertex::new(30.0, 30.0, 0.3),
        PolyVertex::new(0.0, 30.0, -0.7),
    ];
    for closed in [false, true] {
        let g = Geometry::Polyline { vertices: vertices.clone(), closed };
        let (bottom, right, curve) = (v(15.0, 0.0), v(30.0, 15.0), g.segments()[2].point_at(0.5));
        let Geometry::Polyline { vertices: cut, closed: kept } = edit::chamfer_corner(&g, bottom, right, 5.0).unwrap()
        else {
            panic!()
        };
        assert_eq!(kept, closed);
        assert_eq!((cut[0], &cut[3..]), (vertices[0], &vertices[2..]), "나머지 정점은 비트까지 같다");
        assert_eq!((cut[1], cut[2]), (PolyVertex::new(25.0, 0.0, 0.0), PolyVertex::new(30.0, 5.0, 0.0)));
        assert!(edit::chamfer_corner(&g, right, curve, 5.0).is_err());
        assert!(edit::chamfer_corner(&g, curve, right, 0.0).is_err());
        assert!(edit::preview_fillet(&g, right, None, curve, 5.0).is_err());
    }
    // 열린 경로의 처음과 마지막 변은 점이 같아도 이웃이 아니다.
    let open = poly(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 0.0)], false);
    assert!(edit::chamfer_corner(&open, v(5.0, 0.0), v(4.0, 4.0), 1.0).is_err());
    assert!(edit::chamfer_corner(&open, v(5.0, 0.0), v(10.0, 5.0), 1.0).is_ok());
    // 일직선으로 이어진 변과 되돌아 겹친 변.
    for bend in [(20.0, 0.0), (4.0, 0.0)] {
        let flat = poly(&[(0.0, 0.0), (10.0, 0.0), bend], false);
        let second = v((10.0 + bend.0) / 2.0, if bend.0 > 10.0 { 0.0 } else { 1e-3 });
        assert!(edit::chamfer_corner(&flat, v(1.0, 0.0), second, 0.0).is_err(), "{bend:?}");
    }
    for g in [line((0.0, 0.0), (9.0, 0.0)), Geometry::Circle { center: v(0.0, 0.0), radius: 3.0 }] {
        assert!(edit::chamfer_corner(&g, v(0.0, 0.0), v(9.0, 0.0), 1.0).is_err());
    }
}

/// 미리보기의 선·호·점은 실행한 결과와 같다.
#[test]
fn corner_previews_match_the_edit() {
    let (p, q) = (v(10.0, 0.0), v(0.0, 10.0));
    let (a, b) = (line((-3.0, 0.0), (20.0, 0.0)), line((0.0, 20.0), (0.0, 4.0)));
    let rect = Geometry::rect_from_corners(v(0.0, 0.0), v(20.0, 20.0));
    for tool in ["chamfer", "fillet"] {
        let preview = |first: &Geometry, second: Option<&Geometry>, size| match tool {
            "chamfer" => edit::preview_chamfer(first, p, second, q, size),
            _ => edit::preview_fillet(first, p, second, q, size),
        };
        let mut ed = Editor::default();
        let (ia, ib) = (draw(&mut ed, a.clone()), draw(&mut ed, b.clone()));
        let shown = preview(&a, Some(&b), 5.0).unwrap();
        ed.execute(match corner_cmd(tool, ia, (p.x, p.y), (q.x, q.y), 5.0) {
            Command::Chamfer { first, pick_first, pick_second, distance, .. } => {
                Command::Chamfer { first, pick_first, second: ib, pick_second, distance }
            }
            Command::Fillet { first, pick_first, pick_second, radius, .. } => {
                Command::Fillet { first, pick_first, second: ib, pick_second, radius }
            }
            _ => unreachable!(),
        })
        .unwrap();
        assert_eq!(shown.link, Some(ed.doc().entities().last().unwrap().geometry.clone()), "{tool}");
        assert!(shown.points[0].distance(v(5.0, 0.0)) < 1e-9 && shown.points[1].distance(v(0.0, 5.0)) < 1e-9);

        let id = draw(&mut ed, rect.clone());
        let shown = preview(&rect, None, 5.0).unwrap();
        ed.execute(corner_cmd(tool, id, (p.x, p.y), (q.x, q.y), 5.0)).unwrap();
        // 경로는 왼쪽 변에서 아래 변으로 진행한다.
        let made = geo(&ed, id).segments()[0];
        let link = shown.link.unwrap().segments()[0];
        for t in [0.0, 0.5, 1.0] {
            let on_link = link.point_at(link.closest_param(made.point_at(t)));
            assert!(on_link.distance(made.point_at(t)) < 1e-9, "{tool} {t}");
        }
        assert!(shown.points[0].distance(made.start()) < 1e-9 && shown.points[1].distance(made.end()) < 1e-9);
        for (second, size) in [(Some(&b), 30.0), (None, 30.0), (None, f64::NAN), (Some(&rect), 5.0), (Some(&a), 5.0)] {
            assert!(preview(if second.is_some() { &a } else { &rect }, second, size).is_err(), "{tool} {size}");
        }
    }
    for second in [Some(&b), None] {
        let c = edit::preview_chamfer(if second.is_some() { &a } else { &rect }, p, second, q, 0.0).unwrap();
        assert_eq!((c.link, c.points), (None, vec![v(0.0, 0.0)]), "0이면 교점 하나뿐이다");
    }
}
