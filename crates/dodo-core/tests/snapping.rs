use dodo_core::document::layers;
use dodo_core::snap::PointerOffset;
use dodo_core::*;

const PX: f64 = 10.0; // px/mm

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}
fn only(kinds: &[SnapKind]) -> SnapSettings {
    let mut s = SnapSettings::none();
    kinds.iter().for_each(|&k| s.set(k, true));
    s
}
fn query(cursor: Vec2) -> SnapQuery {
    SnapQuery { cursor, reference: None, px_per_mm: PX, enter_px: 14.0, exit_px: 20.0, previous: None }
}
fn hit(doc: &Document, s: &SnapSettings, q: SnapQuery) -> SnapHit {
    doc.snap(s, &q).hit.unwrap_or_else(|| panic!("스냅 없음: {q:?}"))
}

#[test]
fn every_object_snap_on_bracket() {
    let doc = sample::bracket();
    use SnapKind::*;
    for (kind, near, exact) in [
        (Endpoint, v(68.4, -45.5), v(68.0, -45.0)),
        (Midpoint, v(0.6, -45.4), v(0.0, -45.0)),
        (Center, v(60.3, 25.2), v(60.0, 25.0)),
        (Center, v(23.8, 0.4), v(24.0, 0.0)),
        (Quadrant, v(67.3, 25.4), v(67.0, 25.0)),
        (Quadrant, v(35.3, 0.4), v(35.0, 0.0)),
        (Intersection, v(0.3, -0.4), v(0.0, 0.0)),
    ] {
        let h = hit(&doc, &only(&[kind]), query(near));
        assert_eq!(h.kind, kind);
        assert!(h.point.distance(exact) < 1e-9, "{kind:?}: {:?}", h.point);
        assert!(h.entity.is_some());
    }
    let q = SnapQuery { reference: Some(v(10.0, 20.0)), ..query(v(10.4, 45.3)) };
    let h = hit(&doc, &only(&[Perpendicular]), q);
    assert!(h.point.distance(v(10.0, 45.0)) < 1e-9);
    // 원에 대한 수선의 발은 중심과 기준점을 잇는 직선 위에 있다.
    let q = SnapQuery { reference: Some(v(0.0, 25.0)), ..query(v(53.1, 25.6)) };
    assert!(hit(&doc, &only(&[Perpendicular]), q).point.distance(v(53.0, 25.0)) < 1e-9);
}

#[test]
fn priority_and_distance_order() {
    let doc = sample::bracket();
    // 외곽 중점(0,-45)과 중심선 교차점이 같은 위치이면 표 순서상 Midpoint가 앞선다.
    let h = hit(&doc, &only(&[SnapKind::Intersection, SnapKind::Midpoint]), query(v(0.2, -45.1)));
    assert_eq!(h.kind, SnapKind::Midpoint);
    // 더 가까운 후보가 우선한다.
    let h = hit(&doc, &only(&[SnapKind::Center, SnapKind::Quadrant]), query(v(66.5, 25.0)));
    assert_eq!(h.kind, SnapKind::Quadrant);
}

#[test]
fn enter_exit_hysteresis() {
    let doc = sample::bracket();
    let s = only(&[SnapKind::Endpoint]);
    let at = |px: f64| v(68.0 + px / PX, -45.0 - 0.0);
    assert!(doc.snap(&s, &query(at(15.0))).hit.is_none());
    let first = hit(&doc, &s, query(at(13.0)));
    let held = |px| doc.snap(&s, &SnapQuery { previous: Some(first), ..query(at(px)) }).hit;
    assert_eq!(held(19.0), Some(first));
    assert_eq!(held(21.0), None);
}

#[test]
fn grid_only_without_objects() {
    let doc = sample::bracket();
    let s = only(&[SnapKind::Grid, SnapKind::Center]);
    assert_eq!(hit(&doc, &s, query(v(60.5, 25.5))).kind, SnapKind::Center);
    let h = hit(&doc, &s, query(v(40.4, 29.5)));
    assert_eq!((h.kind, h.point, h.entity), (SnapKind::Grid, v(40.0, 30.0), None));
}

#[test]
fn grid_step_is_shared_and_validated() {
    let mut ed = Editor::default();
    let s = only(&[SnapKind::Grid]);
    let at = |ed: &Editor, p| hit(ed.doc(), &s, query(p)).point;
    assert_eq!(ed.doc().grid_step_mm(), 10.0);
    for step in [1.0, 5.0, 10.0, 25.0, 50.0] {
        ed.set_grid_step(step).unwrap();
        for (i, j) in [(1.0, -1.0), (-3.0, 2.0), (0.0, 0.0)] {
            assert_eq!(at(&ed, v(i * step + 0.3, j * step - 0.4)), v(i * step, j * step));
        }
    }
    ed.set_grid_step(25.0).unwrap();
    let far = SnapQuery { px_per_mm: 4.0, ..query(v(24.0, -26.0)) };
    assert_eq!(hit(ed.doc(), &s, far).point, v(25.0, -25.0));
    assert!(!ed.set_grid_step(25.0).unwrap(), "같은 값이면 바뀌지 않는다");
    for bad in [0.0, -5.0, f64::NAN, f64::INFINITY, 1e-9] {
        assert!(ed.set_grid_step(bad).is_err(), "{bad}");
    }
    assert_eq!(ed.doc().grid_step_mm(), 25.0);
    assert!(!ed.history().can_undo(), "보기 설정은 이력에 남지 않는다");
}

#[test]
fn ortho_and_polar_constrain_from_reference() {
    let mut s = SnapSettings::none();
    s.set(SnapKind::Polar, true);
    s.set(SnapKind::Ortho, true);
    assert!(!s.is_enabled(SnapKind::Polar), "상호 배타적이어야 한다");
    let empty = Document::default();
    let q = SnapQuery { reference: Some(v(1.0, 1.0)), ..query(v(11.0, 3.0)) };
    let h = hit(&empty, &s, q);
    assert_eq!((h.kind, h.point), (SnapKind::Ortho, v(11.0, 1.0)));
    assert!(empty.snap(&s, &query(v(11.0, 3.0))).hit.is_none(), "기준점이 없으면 구속하지 않는다");

    s.set(SnapKind::Polar, true);
    assert!(!s.is_enabled(SnapKind::Ortho));
    let h = hit(&empty, &s, SnapQuery { reference: Some(v(0.0, 0.0)), ..query(v(10.0, 5.5)) });
    assert_eq!(h.kind, SnapKind::Polar);
    assert!((h.point.to_angle().to_degrees() - 30.0).abs() < 1e-9);

    // 구속선 위의 후보는 허용하고 벗어난 후보는 버린다.
    let doc = sample::bracket();
    let mut s = only(&[SnapKind::Center]);
    s.set(SnapKind::Ortho, true);
    let on = SnapQuery { reference: Some(v(0.0, 25.0)), ..query(v(60.5, 25.5)) };
    assert_eq!(hit(&doc, &s, on).kind, SnapKind::Center);
    let off = SnapQuery { reference: Some(v(0.0, 24.5)), ..query(v(60.5, 25.5)) };
    let h = hit(&doc, &s, off);
    assert_eq!((h.kind, h.point), (SnapKind::Ortho, v(60.5, 24.5)));
}

#[test]
fn locked_or_hidden_layers_do_not_snap() {
    let mut ed = Editor::new(sample::bracket());
    let s = only(&[SnapKind::Center]);
    ed.execute(Command::SetLayerLocked { layer: layers::HOLES, locked: true }).unwrap();
    assert!(ed.doc().snap(&s, &query(v(60.0, 25.0))).hit.is_none());
    assert!(
        ed.doc().hit_test(v(67.0, 25.0), 1.0).is_some_and(|id| ed.doc().entity(id).unwrap().layer != layers::HOLES)
    );
    ed.undo();
    ed.execute(Command::SetLayerVisible { layer: layers::HOLES, visible: false }).unwrap();
    assert!(ed.doc().snap(&s, &query(v(60.0, 25.0))).hit.is_none());
}

#[test]
fn finger_offset_flips_with_hysteresis() {
    let mut o = PointerOffset::default();
    let d = 3.0;
    assert_eq!(o.apply(v(500.0, 900.0), d), v(500.0, 756.0));
    assert_eq!(o.apply(v(500.0, 55.0 * d), d).y, 55.0 * d + 144.0);
    assert_eq!(o.apply(v(500.0, 60.0 * d), d).y, 60.0 * d + 144.0, "8dp 안에서는 유지");
    assert_eq!(o.apply(v(500.0, 65.0 * d), d).y, 65.0 * d - 144.0);
}

#[test]
fn offset_cursor_roundtrips_to_world() {
    let doc = sample::bracket();
    let vp = v(1080.0, 1920.0);
    let cam = doc.fit_camera(vp, 40.0);
    let target = v(60.0, 25.0);
    let finger = cam.world_to_screen(target, vp) + v(0.0, 144.0);
    let cursor = cam.screen_to_world(PointerOffset::default().apply(finger, 3.0), vp);
    assert!(cursor.distance(target) <= 1e-6);
}
