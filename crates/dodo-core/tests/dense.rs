//! 밀집 도면에서 공간 인덱스·스냅·레이어 인덱스가 전수 검사와 같은 답을 내는지 검사한다.

use dodo_core::document::layers;
use dodo_core::pdf_io::{PdfOptions, PdfScope, export_with_options};
use dodo_core::*;
use std::collections::HashSet;
use std::f64::consts::{FRAC_PI_2, TAU};

const PX: f64 = 10.0; // px/mm
const ENTER: f64 = 1.4; // mm

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}
fn line(a: Vec2, b: Vec2) -> Geometry {
    Geometry::Line { a, b }
}
fn only(kinds: &[SnapKind]) -> SnapSettings {
    let mut s = SnapSettings::none();
    kinds.iter().for_each(|&k| s.set(k, true));
    s
}
fn query(cursor: Vec2) -> SnapQuery {
    SnapQuery { cursor, reference: None, px_per_mm: PX, enter_px: ENTER * PX, exit_px: 2.0 * PX, previous: None }
}
fn draw(ed: &mut Editor, layer: LayerId, geometry: Vec<Geometry>) -> Vec<EntityId> {
    ed.execute(Command::Draw { layer: Some(layer), geometry }).unwrap()
}

/// 재현 가능한 의사 난수(0 이상 1 미만).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn point(&mut self, size: f64) -> Vec2 {
        v(self.next(), self.next()) * size
    }
}

const SIZE: f64 = 220.0;
const COUNT: usize = 5_600;

/// 선·원·호·사각형을 섞은 고정 도면. 일부는 숨기거나 잠근 레이어에 있다.
fn dense() -> Editor {
    let mut ed = Editor::new(Document::new("밀집"));
    let mut r = Lcg(7);
    let on = [layers::OUTLINE, layers::HOLES, layers::HIDDEN, layers::AUXILIARY];
    for layer in on {
        let shapes = (0..COUNT / on.len()).map(|i| {
            let (p, d) = (r.point(SIZE), r.point(8.0) - Vec2::splat(4.0));
            match i % 4 {
                0 | 1 => line(p, p + d + Vec2::splat(0.01)),
                2 => Geometry::Arc {
                    center: p,
                    radius: 0.5 + r.next() * 4.0,
                    start: r.next() * TAU,
                    sweep: 1.0 + r.next(),
                },
                _ if i % 8 == 3 => Geometry::Circle { center: p, radius: 0.5 + r.next() * 3.0 },
                _ => Geometry::Rectangle { center: p, width: 1.0 + r.next() * 5.0, height: 2.0, rotation: r.next() },
            }
        });
        let shapes = shapes.collect();
        draw(&mut ed, layer, shapes);
    }
    ed.execute(Command::SetLayerVisible { layer: layers::HIDDEN, visible: false }).unwrap();
    ed.execute(Command::SetLayerLocked { layer: layers::AUXILIARY, locked: true }).unwrap();
    ed
}

/// 인덱스 없이 모든 객체를 훑어 구한 스냅 후보와 커서의 최단 거리.
fn nearest_by_scan(doc: &Document, cursor: Vec2) -> Option<f64> {
    let mut points = vec![];
    let mut near = vec![];
    for e in doc.entities().filter(|e| doc.is_editable(e)) {
        for s in e.geometry.segments() {
            if !matches!(e.geometry, Geometry::Circle { .. }) {
                points.extend([s.start(), s.end(), s.point_at(0.5)]);
            }
            if let Seg::Arc { center, radius, start, sweep } = s {
                points.push(center);
                let quarter = |i: i32| f64::from(i) * FRAC_PI_2;
                let on = (0..4).map(quarter).filter(|a| Seg::arc_param(radius, start, sweep, *a).is_some());
                points.extend(on.map(|a| center + geom::unit(a) * radius));
            }
            if s.distance(cursor) <= ENTER + 1e-6 {
                near.push((e.id, s));
            }
        }
    }
    for (i, (id, a)) in near.iter().enumerate() {
        points.extend(near[i + 1..].iter().filter(|(other, _)| other != id).flat_map(|(_, b)| a.intersect(b)));
    }
    points.into_iter().map(|p| p.distance(cursor)).filter(|d| *d <= ENTER).min_by(f64::total_cmp)
}

#[test]
fn query_matches_a_full_scan() {
    let ed = dense();
    let doc = ed.doc();
    assert!(doc.entities().len() >= 5_000 && doc.index_is_consistent());
    let mut r = Lcg(11);
    for i in 0..300 {
        let area = Aabb::around(r.point(SIZE), [0.0, 0.5, 5.0, 60.0, 500.0][i % 5]);
        let ids: Vec<_> = doc.query(area).iter().map(|e| e.id).collect();
        assert!(ids.is_sorted_by(|a, b| a < b), "ID 오름차순이고 중복이 없다");
        // 인덱스는 호의 중심까지 품으므로 실제 경계로 거르면 전수 검사와 같아야 한다.
        let hits = |e: &&Entity| e.geometry.bbox().intersects(area);
        let exact: Vec<_> = doc.query(area).into_iter().filter(hits).map(|e| e.id).collect();
        let scanned: Vec<_> = doc.entities().filter(hits).map(|e| e.id).collect();
        assert_eq!(exact, scanned, "{area:?}");
    }
    assert!(doc.query(Aabb::EMPTY).is_empty());
}

/// 경계에 정확히 닿는 객체는 포함하고 아주 조금 떨어진 객체는 뺀다.
#[test]
fn query_includes_touching_bounds() {
    let mut ed = Editor::default();
    let id = draw(&mut ed, layers::OUTLINE, vec![line(v(10.0, 0.0), v(20.0, 5.0))])[0];
    let found = |min, max| ed.doc().query(Aabb { min, max }).iter().map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(found(v(0.0, 0.0), v(10.0, 9.0)), [id]);
    assert_eq!(found(v(20.0, 5.0), v(30.0, 9.0)), [id]);
    assert!(found(v(0.0, 0.0), v(10.0 - 1e-9, 9.0)).is_empty());
}

#[test]
fn snap_matches_a_full_scan() {
    let ed = dense();
    let s = SnapSettings::default();
    let mut r = Lcg(23);
    let (mut hits, mut misses) = (0, 0);
    for i in 0..400 {
        // 일부는 도면 밖에서 찾아 미적중도 확인한다.
        let cursor = r.point(SIZE) + if i % 10 == 0 { v(SIZE + 20.0, 0.0) } else { Vec2::ZERO };
        let hit = ed.doc().snap(&s, &query(cursor)).hit;
        match (hit, nearest_by_scan(ed.doc(), cursor)) {
            (Some(h), Some(d)) => {
                // 화면에서 0.001px 안쪽은 동률로 본다.
                assert!((h.point.distance(cursor) - d).abs() <= 1.5e-3 / PX, "{cursor}: {h:?}, 전수 {d}");
                assert!(ed.doc().is_editable(ed.doc().entity(h.entity.unwrap()).unwrap()), "숨김·잠금은 제외한다");
                hits += 1;
            }
            (None, None) => misses += 1,
            other => panic!("{cursor}: {other:?}"),
        }
    }
    assert!(hits > 100 && misses >= 40, "적중 {hits}, 미적중 {misses}");
}

/// 커서에서 1.0~1.3mm 떨어진 짧은 조각. 서로도, 커서 근처의 선과도 만나지 않는다.
fn far_pieces(n: usize) -> Vec<Geometry> {
    (0..n)
        .map(|i| {
            let u = geom::unit(0.2 + i as f64 / n as f64);
            line(u * 1.0, u * 1.3)
        })
        .collect()
}

/// 앞쪽 ID가 상한을 먼 조각으로 채워도, 뒤쪽 ID의 가까운 교차점을 어떤 입력 순서에서든 찾는다.
#[test]
fn near_intersection_survives_many_far_pieces() {
    let s = only(&[SnapKind::Intersection]);
    let half = |a: f64, r: f64| line(-geom::unit(a) * r, geom::unit(a) * r);
    let arc = Geometry::Arc { center: v(0.05, -2.0), radius: 2.0, start: 1.2, sweep: 0.75 };
    for pair in [[half(1.8, 0.9), half(2.6, 0.9)], [arc, half(1.8, 0.9)]] {
        let segs = pair.each_ref().map(|g| g.segments()[0]);
        let expected = segs[0].intersect(&segs[1]);
        assert_eq!(expected.len(), 1);
        for order in 0..3 {
            let mut shapes = far_pieces(400);
            match order {
                0 => shapes.extend(pair.clone()),
                1 => shapes.splice(0..0, pair.clone()).for_each(drop),
                _ => {
                    shapes.reverse();
                    shapes.push(pair[1].clone());
                    shapes.insert(200, pair[0].clone());
                }
            }
            let mut ed = Editor::default();
            draw(&mut ed, layers::OUTLINE, shapes);
            let hit = ed.doc().snap(&s, &query(v(0.02, 0.01))).hit.expect("가까운 교차점");
            assert_eq!(hit.kind, SnapKind::Intersection);
            assert!(hit.point.distance(expected[0]) < 1e-9, "순서 {order}: {hit:?} != {expected:?}");
        }
    }
}

/// 거리는 무한 직선이나 전체 원이 아니라 유한한 조각까지 잰다.
#[test]
fn pieces_are_ranked_by_their_finite_extent() {
    // 연장하면 커서를 지나지만 실제로는 1mm 밖에 있는 조각이 상한보다 많다.
    let mut shapes = far_pieces(300);
    shapes.extend((0..300).map(|i| {
        let start = 3.4 + f64::from(i) * 1e-3;
        // 커서를 지나는 원의 반대편 조각.
        Geometry::Arc { center: geom::unit(start) * 0.6, radius: 0.6, start: start - 0.05, sweep: 0.1 }
    }));
    shapes.extend([line(v(-0.4, 0.3), v(0.4, 0.3)), line(v(0.0, 0.0), v(0.0, 0.6))]);
    let mut ed = Editor::default();
    draw(&mut ed, layers::OUTLINE, shapes);
    let hit = ed.doc().snap(&only(&[SnapKind::Intersection]), &query(Vec2::ZERO)).hit.unwrap();
    assert!(hit.point.distance(v(0.0, 0.3)) < 1e-9, "{hit:?}");
}

/// 거리가 모두 같으면 앞선 ID가 남는다. 결과는 반복해도, 커서가 조금 움직여도 흔들리지 않는다.
#[test]
fn equal_distances_fall_back_to_entity_order() {
    // 원점에서 만나는 선은 커서(원점)까지의 거리가 전부 0이다.
    let shapes = (0..400).map(|i| {
        let u = geom::unit(f64::from(i) * 0.007 + 0.01);
        line(-u, u)
    });
    let mut ed = Editor::default();
    let ids = draw(&mut ed, layers::OUTLINE, shapes.collect());
    let s = only(&[SnapKind::Intersection]);
    let first = ed.doc().snap(&s, &query(Vec2::ZERO)).hit.unwrap();
    assert!(first.point.length() < 1e-9 && first.entity.unwrap() < ids[256]);
    assert_eq!(ed.doc().snap(&s, &query(Vec2::ZERO)).hit, Some(first));
    let held = SnapQuery { previous: Some(first), ..query(v(1e-3, 2e-3)) };
    assert!(ed.doc().snap(&s, &held).hit.unwrap().point.distance(first.point) < 1e-9);
}

/// 경계 상자가 닿기만 하는 접점과 끝점도 교차점이다.
#[test]
fn bounds_filter_keeps_contacts() {
    let s = only(&[SnapKind::Intersection]);
    let circle = Geometry::Circle { center: Vec2::ZERO, radius: 3.0 };
    let turned = |a: f64| line(geom::unit(a) * 3.0, geom::unit(a) * 5.0);
    for (a, b, at) in [
        (circle.clone(), line(v(-5.0, 3.0), v(5.0, 3.0)), v(0.0, 3.0)),
        (circle.clone(), Geometry::Circle { center: v(5.0, 0.0), radius: 2.0 }, v(3.0, 0.0)),
        (circle.clone(), turned(0.0), v(3.0, 0.0)),
        (circle, turned(2.5), geom::unit(2.5) * 3.0),
        (line(v(0.0, 0.0), v(4.0, 0.0)), line(v(4.0, 0.0), v(4.0, 4.0)), v(4.0, 0.0)),
        // 교차 판정의 허용치(1e-7mm)만큼 벌어진 끝점.
        (line(v(0.0, 0.0), v(4.0, 0.0)), line(v(2.0, 5e-8), v(2.0, 4.0)), v(2.0, 0.0)),
    ] {
        let mut ed = Editor::default();
        draw(&mut ed, layers::OUTLINE, vec![a, b]);
        let hit = ed.doc().snap(&s, &query(at + v(0.1, 0.05))).hit.unwrap_or_else(|| panic!("{at} 접점"));
        assert!(hit.point.distance(at) < 1e-6, "{hit:?} != {at}");
    }
}

/// 맵과 벡터가 일치하고, 사라진 ID는 찾을 수 없으며, 가시성과 편집 가능 여부가 목록과 같은지.
fn assert_layers(doc: &Document, seen: &mut HashSet<LayerId>) {
    assert!(doc.index_is_consistent());
    seen.extend(doc.layers().iter().map(|l| l.id));
    for id in seen.iter() {
        assert_eq!(doc.layer(*id), doc.layers().iter().find(|l| l.id == *id), "레이어 {id}");
    }
    assert!(doc.layer(0).is_none() && doc.layer(u64::MAX).is_none());
    for e in doc.entities() {
        let l = doc.layers().iter().find(|l| l.id == e.layer).unwrap();
        assert_eq!((doc.is_visible(e), doc.is_editable(e)), (l.visible, l.visible && !l.locked));
    }
    let orphan = Entity { id: 1, layer: 999, construction: false, geometry: line(Vec2::ZERO, Vec2::X) };
    assert!(!doc.is_visible(&orphan) && !doc.is_editable(&orphan));
}

#[test]
fn layer_index_follows_every_change() {
    let mut seen = HashSet::new();
    assert_layers(&Document::default(), &mut seen);
    let mut ed = Editor::new(sample::bracket());
    assert_layers(ed.doc(), &mut seen);
    let steps: [&dyn Fn(&mut Editor); 8] = [
        &|ed| ed.delete_layer(layers::CENTER).unwrap(),
        &|ed| assert!(ed.add_layer("배관", "#C19AFF").is_ok()),
        &|ed| drop(ed.execute(Command::SetLayerVisible { layer: layers::HOLES, visible: false }).unwrap()),
        &|ed| drop(ed.execute(Command::SetLayerLocked { layer: layers::DIMENSION, locked: true }).unwrap()),
        &|ed| ed.delete_layer(layers::OUTLINE).unwrap(),
        &|ed| assert!(ed.add_layer("전기", "#FFF28C").is_ok()),
        &|ed| drop(ed.execute(Command::SetActiveLayer { layer: layers::NOTE }).unwrap()),
        &|ed| ed.delete_layer(layers::NOTE).unwrap(),
    ];
    for step in steps {
        step(&mut ed);
        assert_layers(ed.doc(), &mut seen);
        let loaded = json_io::load(&json_io::save(ed.doc()).unwrap()).unwrap();
        assert_layers(&loaded, &mut seen);
        assert!(loaded.same_content(ed.doc()));
    }
    assert!(ed.doc().layer(layers::CENTER).is_none() && ed.doc().layer(layers::NOTE).is_none());
    let end = ed.doc().clone();
    while ed.undo() {
        assert_layers(ed.doc(), &mut seen);
    }
    assert!(ed.doc().same_content(&sample::bracket()));
    while ed.redo() {
        assert_layers(ed.doc(), &mut seen);
    }
    assert!(ed.doc().same_content(&end));
    // 파생 인덱스는 파일에 남지 않는다.
    let json = String::from_utf8(json_io::save(ed.doc()).unwrap()).unwrap();
    assert!(!json.to_lowercase().contains("index"));
    let (imported, _) = dxf_io::import(&dxf_io::export(ed.doc()).unwrap().0, "왕복").unwrap();
    assert_layers(&imported, &mut HashSet::new());
}

/// 영역 PDF는 전수 검사로 고른 객체만 담은 도면의 PDF와 바이트까지 같다.
#[test]
fn region_pdf_matches_a_full_scan() {
    let ed = dense();
    let region = Aabb { min: v(100.0, 100.0), max: v(160.0, 140.0) };
    let options = PdfOptions { scope: PdfScope::Region(region), ..PdfOptions::default() };
    let (pdf, warnings) = export_with_options(ed.doc(), &options).unwrap();
    assert!(warnings.is_empty());

    let mut reference = Editor::new(ed.doc().clone());
    let outside = |e: &&Entity| !e.geometry.bbox().intersects(region) && ed.doc().is_editable(e);
    let ids: Vec<_> = ed.doc().entities().filter(outside).map(|e| e.id).collect();
    assert!(!ids.is_empty());
    reference.execute(Command::Delete { ids }).unwrap();
    let kept = reference.doc().entities().filter(|e| reference.doc().is_visible(e));
    assert!(kept.count() > 20);
    assert_eq!(export_with_options(reference.doc(), &options).unwrap().0, pdf);
    assert_eq!(export_with_options(ed.doc(), &options).unwrap().0, pdf, "다시 출력해도 같다");
}
