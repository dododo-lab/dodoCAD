//! 분해·결합과 레이어 속성 편집.

use dodo_core::document::{layers, parse_hex};
use dodo_core::edit::{plan_explode, plan_join};
use dodo_core::geom::path_area;
use dodo_core::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}
fn line(a: (f64, f64), b: (f64, f64)) -> Geometry {
    Geometry::Line { a: v(a.0, a.1), b: v(b.0, b.1) }
}
fn arc(center: (f64, f64), radius: f64, start: f64, sweep: f64) -> Geometry {
    Geometry::Arc { center: v(center.0, center.1), radius, start, sweep }
}
fn poly(vertices: &[(f64, f64, f64)], closed: bool) -> Geometry {
    Geometry::Polyline { vertices: vertices.iter().map(|p| PolyVertex::new(p.0, p.1, p.2)).collect(), closed }
}
/// ID는 1부터 순서대로다.
fn editor(geometry: Vec<Geometry>) -> Editor {
    let mut ed = Editor::default();
    ed.execute(Command::Draw { layer: None, geometry }).unwrap();
    Editor::new(ed.doc().clone())
}
fn all(ed: &Editor) -> Vec<EntityId> {
    ed.doc().entities().map(|e| e.id).collect()
}
fn vertices(ed: &Editor, id: EntityId) -> (Vec<PolyVertex>, bool) {
    match &ed.doc().entity(id).unwrap().geometry {
        Geometry::Polyline { vertices, closed } => (vertices.clone(), *closed),
        g => panic!("폴리선이 아님: {g:?}"),
    }
}
fn length(g: &Geometry) -> f64 {
    g.segments().iter().map(Seg::length).sum()
}
fn join_all(ed: &mut Editor) -> Result<Vec<EntityId>> {
    let ids = all(ed);
    ed.select(ids.clone());
    ed.execute(Command::Join { ids })
}
/// 실패한 명령은 문서·선택·이력·다음 ID를 바꾸지 않는다.
fn refused(ed: &mut Editor, command: Command) -> CadError {
    let (doc, selection, position) = (ed.doc().clone(), ed.selection().to_vec(), ed.history().position());
    let error = ed.execute(command).unwrap_err();
    assert!(ed.doc().same_content(&doc) && ed.doc().index_is_consistent());
    assert_eq!((ed.selection(), ed.history().position()), (selection.as_slice(), position));
    error
}
/// 되돌리고 다시 실행했을 때 도면과 선택이 모두 제자리로 온다.
fn round_trip(ed: &mut Editor, before: &Document, selected: &[EntityId]) {
    let (after, result) = (ed.doc().clone(), ed.selection().to_vec());
    for _ in 0..2 {
        ed.select([]);
        assert!(ed.undo());
        assert!(ed.doc().same_content(before) && ed.doc().index_is_consistent());
        assert_eq!(ed.selection(), selected);
        ed.select([]);
        assert!(ed.redo());
        assert!(ed.doc().same_content(&after) && ed.doc().index_is_consistent());
        assert_eq!(ed.selection(), result);
    }
}

#[test]
fn explodes_rectangles_and_polylines_only() {
    let rect = Geometry::Rectangle { center: v(5.0, 5.0), width: 20.0, height: 10.0, rotation: 0.4 };
    // 마지막 닫기 구간도 시계 방향 호다.
    let outline = poly(&[(0.0, 0.0, 0.0), (10.0, 0.0, -0.5), (10.0, 10.0, -1.0)], true);
    let single = poly(&[(50.0, 0.0, 0.0), (60.0, 0.0, 0.0)], false);
    let circle = Geometry::Circle { center: v(0.0, 0.0), radius: 3.0 };
    let mut ed = editor(vec![rect.clone(), outline.clone(), single, circle, line((0.0, 0.0), (1.0, 1.0))]);
    ed.execute(Command::SetEntityLayer { ids: vec![2], layer: layers::HOLES }).unwrap();
    ed.execute(Command::SetEntityConstruction { ids: vec![2], construction: true }).unwrap();
    let (before, ids) = (ed.doc().clone(), all(&ed));
    ed.select(ids.clone());
    let position = ed.history().position();
    let made = ed.execute(Command::Explode { ids: ids.clone() }).unwrap();
    assert_eq!((made.as_slice(), ed.selection()), (&[6, 7, 8, 9, 10, 11, 12][..], &made[..]));
    assert_eq!(ed.history().position(), position + 1, "이력은 한 건이다");
    assert_eq!(all(&ed), [&[3, 4, 5][..], &made].concat());
    for (g, parts) in [(&rect, &made[..4]), (&outline, &made[4..])] {
        for (seg, id) in g.segments().iter().zip(parts) {
            let e = ed.doc().entity(*id).unwrap();
            assert!((length(&e.geometry) - seg.length()).abs() < 1e-9);
            for t in [0.0, 0.3, 1.0] {
                assert!(e.geometry.distance(seg.point_at(t)) < 1e-9);
            }
            let (layer, construction) = if parts.len() == 4 { (1, false) } else { (2, true) };
            assert_eq!((e.layer, e.construction), (layer, construction));
            if let Geometry::Arc { sweep, .. } = e.geometry {
                assert!(sweep > 0.0, "독립 호는 반시계로 저장한다");
            }
        }
    }
    round_trip(&mut ed, &before, &ids);
}

#[test]
fn explode_refuses_when_nothing_can_be_split() {
    let mut ed = editor(vec![
        line((0.0, 0.0), (1.0, 0.0)),
        poly(&[(0.0, 0.0, 0.0), (5.0, 0.0, 0.0)], false),
        Geometry::rect_from_corners(v(0.0, 0.0), v(4.0, 4.0)),
    ]);
    ed.select([1, 2]);
    assert!(matches!(refused(&mut ed, Command::Explode { ids: vec![1, 2] }), CadError::InvalidGeometry(_)));
    assert!(matches!(refused(&mut ed, Command::Explode { ids: vec![] }), CadError::NotFound(_)));
    assert!(matches!(refused(&mut ed, Command::Explode { ids: vec![3, 99] }), CadError::NotFound(_)));
    for (command, locked) in [
        (Command::SetLayerLocked { layer: 1, locked: true }, true),
        (Command::SetLayerVisible { layer: 1, visible: false }, false),
    ] {
        ed.execute(command).unwrap();
        for command in [Command::Explode { ids: vec![3] }, Command::Join { ids: vec![1, 2] }] {
            assert_eq!(matches!(refused(&mut ed, command), CadError::LayerLocked(_)), locked);
        }
        ed.undo();
    }
    // 거의 평평해 반지름이 한계를 넘는 호는 선으로 남는다.
    let mut flat = editor(vec![poly(&[(0.0, 0.0, 1e-11), (100.0, 0.0, 0.0), (100.0, 50.0, 0.0)], false)]);
    flat.execute(Command::Explode { ids: vec![1] }).unwrap();
    assert!(flat.doc().entities().all(|e| matches!(e.geometry, Geometry::Line { .. })));
}

/// 방향과 순서가 섞여도 닫힌 윤곽 하나가 되고, 호의 모양과 내부 정점이 그대로다.
#[test]
fn joins_a_shuffled_slot_into_one_loop() {
    let parts = [
        arc((24.0, 0.0), 11.0, -FRAC_PI_2, PI),
        line((-24.0, -11.0), (24.0, -11.0)),
        poly(&[(-24.0, 11.0, 0.0), (0.0, 11.0, 0.0), (24.0, 11.0, 0.0)], false),
        arc((-24.0, 0.0), 11.0, FRAC_PI_2, PI),
    ];
    let expected = 48.0 * 22.0 + PI * 121.0;
    for order in [[0, 1, 2, 3], [3, 1, 0, 2], [2, 3, 1, 0], [1, 2, 3, 0]] {
        let mut ed = editor(order.iter().map(|&i| parts[i].clone()).collect());
        let before = ed.doc().clone();
        let made = join_all(&mut ed).unwrap();
        assert_eq!((made.len(), ed.doc().entities().len()), (1, 1));
        let (points, closed) = vertices(&ed, made[0]);
        assert!(closed && points.len() == 5, "끝 정점을 중복하지 않는다");
        let segs = ed.doc().entity(made[0]).unwrap().geometry.segments();
        assert!((path_area(&segs).abs() - expected).abs() < 1e-6, "{order:?}");
        round_trip(&mut ed, &before, &[1, 2, 3, 4]);
    }
}

/// 거꾸로 지나는 폴리선은 구간 순서와 bulge의 부호가 함께 뒤집힌다.
#[test]
fn reversed_members_flip_their_bulges() {
    let bent = poly(&[(20.0, 0.0, 0.25), (15.0, 5.0, -0.5), (10.0, 0.0, 0.0)], false);
    let mut ed = editor(vec![line((0.0, 0.0), (10.0, 0.0)), bent.clone()]);
    let made = join_all(&mut ed).unwrap();
    let Geometry::Polyline { vertices: expected, .. } =
        poly(&[(0.0, 0.0, 0.0), (10.0, 0.0, 0.5), (15.0, 5.0, -0.25), (20.0, 0.0, 0.0)], false)
    else {
        unreachable!()
    };
    assert_eq!(vertices(&ed, made[0]), (expected, false));
    let joined = &ed.doc().entity(made[0]).unwrap().geometry;
    for s in bent.segments() {
        assert!(joined.distance(s.point_at(0.5)) < 1e-9);
    }
}

#[test]
fn tolerance_is_inclusive_and_crosses_cells() {
    // 음수 좌표와 칸 경계를 포함해 어느 방향으로 어긋나도 같다.
    for base in [v(0.0, 0.0), v(-3.0, -7.0), v(10.0, 0.00019999), v(-0.0001, 0.0001), v(1e6, -1e6)] {
        for dir in [v(1.0, 0.0), v(-1.0, 0.0), v(0.0, 1.0), v(0.6, -0.8)] {
            for (gap, joins) in [(0.0, true), (0.99e-4, true), (1e-4, true), (1.01e-4, false)] {
                let a = Geometry::Line { a: base + v(-20.0, 3.0), b: base };
                let b = Geometry::Line { a: base + dir * gap, b: base + v(20.0, 9.0) };
                let mut ed = editor(vec![a, b]);
                if joins {
                    let made = join_all(&mut ed).unwrap();
                    assert_eq!(vertices(&ed, made[0]).0[1].point, base, "가장 작은 ID의 끝점을 쓴다");
                } else {
                    assert!(join_all(&mut ed).is_err(), "{base} {dir} {gap}");
                }
            }
        }
    }
    // 이웃끼리는 가깝지만 대표점에서 멀어지는 연쇄는 모호하다.
    let end = |x: f64, far: f64| line((x, 0.0), (x, far));
    let mut drift = editor(vec![end(0.0, 10.0), end(0.9e-4, 20.0), end(1.8e-4, -10.0)]);
    assert!(refused(&mut drift, Command::Join { ids: vec![1, 2, 3] }).to_string().contains("모호"));
}

#[test]
fn branches_use_the_fewest_paths() {
    // T 분기: 홀수점 넷이라 경로 둘이며, 한 간선만 남은 경로도 폴리선이 된다.
    let mut tee =
        editor(vec![line((0.0, 0.0), (-10.0, 0.0)), line((0.0, 0.0), (10.0, 0.0)), line((0.0, 0.0), (0.0, 10.0))]);
    let made = join_all(&mut tee).unwrap();
    assert_eq!(made.len(), 2);
    assert!(made.iter().all(|&id| !vertices(&tee, id).1));
    let total: f64 = tee.doc().entities().map(|e| length(&e.geometry)).sum();
    assert!((total - 30.0).abs() < 1e-9);

    // 8자 고리는 한 점을 두 번 지나는 경로 하나다.
    let ring =
        |x: f64| [line((0.0, 0.0), (x, 5.0)), line((x, 5.0), (x, -5.0)), line((x, -5.0), (0.0, 0.0))].into_iter();
    let mut eight = editor(ring(10.0).chain(ring(-10.0)).collect());
    let made = join_all(&mut eight).unwrap();
    let (points, closed) = vertices(&eight, made[0]);
    assert_eq!((made.len(), points.len(), closed), (1, 6, true));

    // 두 반원 고리와, 끝점이 만나는 폴리선에 붙은 꼬리.
    let mut circle = editor(vec![arc((0.0, 0.0), 5.0, 0.0, PI), arc((0.0, 0.0), 5.0, PI, PI)]);
    let made = join_all(&mut circle).unwrap();
    assert_eq!((vertices(&circle, made[0]).0.len(), vertices(&circle, made[0]).1), (2, true));
    let area = path_area(&circle.doc().entity(made[0]).unwrap().geometry.segments());
    assert!((area.abs() - 25.0 * PI).abs() < 1e-9);
    let knot = poly(&[(0.0, 0.0, 0.0), (5.0, 5.0, 0.0), (-5.0, 5.0, 0.0), (0.0, 0.0, 0.0)], false);
    let mut lasso = editor(vec![knot, line((0.0, 0.0), (0.0, -9.0))]);
    let made = join_all(&mut lasso).unwrap();
    assert_eq!((made.len(), vertices(&lasso, made[0]).0.len(), vertices(&lasso, made[0]).1), (1, 5, false));
    // 양 끝이 거의 맞닿은 호도 모양을 잃지 않는다.
    let mut ring = editor(vec![arc((0.0, 0.0), 5.0, 0.0, TAU - 1e-5), line((5.0, 0.0), (9.0, 0.0))]);
    let made = join_all(&mut ring).unwrap();
    assert!((length(&ring.doc().entity(made[0]).unwrap().geometry) - (10.0 * PI + 4.0)).abs() < 1e-3);
}

#[test]
fn components_keep_their_own_properties() {
    let mut ed = editor(vec![
        line((0.0, 0.0), (10.0, 0.0)),
        line((100.0, 0.0), (110.0, 0.0)),
        Geometry::Circle { center: v(10.0, 0.0), radius: 2.0 },
        line((110.0, 0.0), (110.0, 10.0)),
        line((10.0, 0.0), (10.0, 10.0)),
        line((500.0, 0.0), (510.0, 0.0)),
        // 중간에서 교차하지만 끝점은 닿지 않는다.
        line((5.0, -5.0), (5.0, 5.0)),
    ]);
    ed.execute(Command::SetEntityLayer { ids: vec![2, 5], layer: layers::HOLES }).unwrap();
    ed.execute(Command::SetEntityConstruction { ids: vec![2, 5], construction: true }).unwrap();
    let plan = plan_join(ed.doc(), &[7, 6, 5, 4, 3, 2, 1, 1]).unwrap();
    assert_eq!(plan.iter().map(|r| r.sources.clone()).collect::<Vec<_>>(), [vec![1, 5], vec![2, 4]]);
    let made = join_all(&mut ed).unwrap();
    assert_eq!(all(&ed), [&[3, 6, 7][..], &made].concat(), "무관하거나 혼자인 형상은 남는다");
    let of = |id: u64| ed.doc().entity(id).map(|e| (e.layer, e.construction)).unwrap();
    assert_eq!((of(made[0]), of(made[1])), ((1, false), (2, true)));
    assert_eq!(ed.selection(), made);
}

#[test]
fn degenerate_joins_change_nothing() {
    let (a, b) = ((0.0, 0.0), (10.0, 0.0));
    let cases = [
        vec![line(a, b), line(b, a)],
        vec![line(a, b), line(b, (5.0, 0.0)), line((5.0, 0.0), a)],
        vec![line(a, b), line((20.0, 0.0), (30.0, 0.0))],
        vec![line(a, b)],
        vec![Geometry::rect_from_corners(v(0.0, 0.0), v(5.0, 5.0)), line(a, b)],
        // 같은 호를 되돌아오는 고리.
        vec![arc((0.0, 0.0), 5.0, 0.0, PI), arc((0.0, 0.0), 5.0, 0.0, PI)],
        // 결합할 점 사이보다 짧은 선은 길이가 사라진다.
        vec![line(a, b), line(b, (10.00005, 0.0))],
    ];
    for geometry in cases {
        let mut ed = editor(geometry);
        let ids = all(&ed);
        ed.select(ids.clone());
        assert!(plan_join(ed.doc(), &ids).is_err());
        assert!(matches!(refused(&mut ed, Command::Join { ids }), CadError::InvalidGeometry(_)));
    }
    // 한 성분이 잘못되면 나머지도 그대로 둔다.
    let mut ed =
        editor(vec![line(a, b), line(b, (10.0, 9.0)), line((50.0, 0.0), (60.0, 0.0)), line((60.0, 0.0), (50.0, 0.0))]);
    refused(&mut ed, Command::Join { ids: vec![1, 2, 3, 4] });
}

#[test]
fn exploding_and_joining_are_inverse() {
    let outline = poly(&[(0.0, 0.0, 0.3), (30.0, 0.0, 0.0), (30.0, 20.0, -0.6), (0.0, 20.0, 1.0)], true);
    let mut ed = editor(vec![outline.clone()]);
    let parts = ed.execute(Command::Explode { ids: vec![1] }).unwrap();
    assert!(plan_explode(ed.doc(), &parts).is_err() && plan_join(ed.doc(), &parts).is_ok());
    let made = ed.execute(Command::Join { ids: parts }).unwrap();
    let joined = &ed.doc().entity(made[0]).unwrap().geometry;
    assert!(joined.is_closed());
    let area = |g: &Geometry| path_area(&g.segments()).abs();
    assert!((area(joined) - area(&outline)).abs() < 1e-9);
}

/// 한 점에 모인 선과 긴 사슬도 바로 끝난다.
#[test]
fn large_joins_stay_fast() {
    let n = 20_000;
    let star = (0..n).map(|i| Geometry::Line { a: Vec2::ZERO, b: geom::unit(f64::from(i) * TAU / f64::from(n)) * 1e3 });
    let ed = editor(star.collect());
    let plan = plan_join(ed.doc(), &all(&ed)).unwrap();
    assert_eq!((plan.len(), plan[0].geometry.len()), (1, n as usize / 2));
    let ed = editor((0..n).map(|i| line((f64::from(i), 0.0), (f64::from(i) + 1.0, 0.0))).collect());
    let plan = plan_join(ed.doc(), &all(&ed)).unwrap();
    assert_eq!((plan[0].geometry.len(), plan[0].geometry[0].segments().len()), (1, n as usize));
}

/// 다른 명령은 이력이 선택을 바꾸지 않고, 상한을 넘겨도 선택 기록이 어긋나지 않는다.
#[test]
fn only_rebuilds_restore_the_selection() {
    let mut ed = editor(vec![line((0.0, 0.0), (1.0, 0.0)), line((5.0, 5.0), (9.0, 5.0))]);
    ed.select([1]);
    ed.execute(Command::Move { ids: vec![1], delta: v(1.0, 0.0) }).unwrap();
    ed.select([2]);
    ed.undo();
    assert_eq!(ed.selection(), [2]);
    ed.redo();
    assert_eq!(ed.selection(), [2]);
    for i in 0..250 {
        let g = vec![Geometry::rect_from_corners(v(0.0, 0.0), v(1.0 + f64::from(i), 1.0))];
        let id = ed.execute(Command::Draw { layer: None, geometry: g }).unwrap()[0];
        ed.select([id]);
        ed.execute(Command::Explode { ids: vec![id] }).unwrap();
        assert_eq!(ed.selection().len(), 4);
    }
    let mut undone = 0;
    while ed.undo() {
        undone += 1;
        let expected = usize::from(undone % 2 == 1);
        assert_eq!(ed.selection().len(), expected, "분해를 되돌리면 사각형을 다시 고른다");
    }
    assert_eq!(undone, 200);
}

#[test]
fn update_layer_changes_four_fields_once() {
    let mut ed = Editor::new(sample::bracket());
    ed.execute(Command::SetLayerLocked { layer: 2, locked: true }).unwrap();
    ed.execute(Command::SetLayerVisible { layer: 2, visible: false }).unwrap();
    let before = ed.doc().clone();
    let update = |layer: u64, name: &str, hex: &str, line_type, extrudable| Command::UpdateLayer {
        layer,
        name: name.into(),
        color: parse_hex(hex).unwrap(),
        line_type,
        extrudable,
    };
    let position = ed.history().position();
    ed.execute(update(2, "  가공선 ", "#123456", LineType::Hidden, false)).unwrap();
    let expected = Layer {
        id: 2,
        name: "가공선".into(),
        color: [0x12, 0x34, 0x56],
        visible: false,
        locked: true,
        line_type: LineType::Hidden,
        extrudable: false,
    };
    assert_eq!((ed.doc().layer(2), ed.history().position()), (Some(&expected), position + 1));
    let order = |d: &Document| d.layers().iter().map(|l| l.id).collect::<Vec<_>>();
    assert_eq!((order(ed.doc()), ed.doc().active_layer()), (order(&before), before.active_layer()));
    // 같은 값은 이력을 남기지 않고 자기 이름은 중복이 아니다.
    ed.execute(update(2, "가공선", "#123456", LineType::Hidden, false)).unwrap();
    assert_eq!(ed.history().position(), position + 1);
    let saved = json_io::load(&json_io::save(ed.doc()).unwrap()).unwrap();
    assert!(saved.same_content(ed.doc()));
    ed.undo();
    assert!(ed.doc().same_content(&before));
    ed.redo();
    assert_eq!(ed.doc().layer(2), Some(&expected));

    for name in ["", "  ", "줄\n바꿈", " 외곽 ", &"가".repeat(256)] {
        refused(&mut ed, update(2, name, "#123456", LineType::Center, true));
    }
    assert!(matches!(refused(&mut ed, update(99, "", "#123456", LineType::Center, true)), CadError::NotFound(_)));
    ed.execute(update(2, &"가".repeat(255), "#123456", LineType::Center, true)).unwrap();
    ed.execute(update(3, "Cut", "#123456", LineType::Center, true)).unwrap();
    refused(&mut ed, update(4, "CUT", "#123456", LineType::Center, true));
    ed.execute(update(3, "CUT", "#123456", LineType::Center, true)).unwrap();
}

/// 이름·색·선종은 DXF로도 오간다.
#[test]
fn edited_layers_survive_dxf() {
    let mut ed = Editor::new(sample::bracket());
    let command = Command::UpdateLayer {
        layer: 1,
        name: "절단".into(),
        color: [0xFF, 0x80, 0x10],
        line_type: LineType::Hidden,
        extrudable: true,
    };
    ed.execute(command).unwrap();
    let (data, _) = dxf_io::export(ed.doc()).unwrap();
    let (doc, _) = dxf_io::import(&data, "왕복").unwrap();
    let layer = doc.layers().iter().find(|l| l.name == "절단").unwrap();
    assert_eq!((layer.color, layer.line_type), ([0xFF, 0x80, 0x10], LineType::Hidden));
    for t in [LineType::Continuous, LineType::Center, LineType::Hidden] {
        assert_eq!(LineType::parse(t.name()), Some(t));
    }
    assert_eq!(LineType::parse("dashed"), None);
}
