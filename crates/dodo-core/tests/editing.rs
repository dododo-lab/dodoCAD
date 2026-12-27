use dodo_core::document::layers;
use dodo_core::*;
use std::f64::consts::{FRAC_PI_2, PI};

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

#[test]
fn ten_thousand_edits_undo_redo() {
    let mut ed = Editor::new(sample::bracket());
    let start = ed.doc().clone();
    for i in 0..10_000u32 {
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
    assert_eq!(undone, 10_000);
    assert!(ed.doc().same_content(&start) && ed.doc().index_is_consistent());
    assert_eq!(ed.history().position(), 0);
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
