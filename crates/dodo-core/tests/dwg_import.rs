//! DWG 가져오기. 표본은 `acadrust`의 쓰기 기능으로 버전마다 실제 바이너리를 만든다.

#[path = "../examples/export_dwg_sample.rs"]
mod fixture;

use acadrust::entities::*;
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{CadDocument, Color, DwgWriter, EntityType};
use dodo_core::dwg_io::{import, is_dwg};
use dodo_core::{CadError, DimensionKind, Document, Geometry, LineType, Vec2, json_io};
use fixture::{CENTER, OUTLINE, add_block, add_layer, drawing, on, point, sample};
use std::f64::consts::{FRAC_PI_2, TAU};

const VERSIONS: [(DxfVersion, &[u8]); 6] = [
    (DxfVersion::AC1015, b"AC1015"),
    (DxfVersion::AC1018, b"AC1018"),
    (DxfVersion::AC1021, b"AC1021"),
    (DxfVersion::AC1024, b"AC1024"),
    (DxfVersion::AC1027, b"AC1027"),
    (DxfVersion::AC1032, b"AC1032"),
];

fn bytes(doc: &CadDocument) -> Vec<u8> {
    DwgWriter::write_to_vec(doc).unwrap()
}

fn open(doc: &CadDocument) -> (Document, Vec<String>) {
    let (out, warnings) = import(&bytes(doc), "표본").unwrap();
    assert!(out.index_is_consistent());
    // 저장 형식으로 왕복해도 ID·활성 레이어·형상이 유효해야 한다.
    assert!(json_io::load(&json_io::save(&out).unwrap()).unwrap().same_content(&out));
    (out, warnings)
}

fn with(entities: impl IntoIterator<Item = EntityType>) -> CadDocument {
    let mut doc = drawing(DxfVersion::AC1032);
    for e in entities {
        doc.add_entity(e).unwrap();
    }
    doc
}

fn geometries(doc: &Document) -> Vec<&Geometry> {
    doc.entities().map(|e| &e.geometry).collect()
}

fn one(entity: EntityType) -> Geometry {
    let (doc, _) = open(&with([entity]));
    assert_eq!(doc.entities().len(), 1);
    geometries(&doc)[0].clone()
}

fn message(result: dodo_core::Result<(Document, Vec<String>)>) -> String {
    match result.unwrap_err() {
        CadError::Dwg(m) => m,
        e => panic!("{e:?}"),
    }
}

fn near(a: Vec2, x: f64, y: f64) -> bool {
    a.distance(Vec2::new(x, y)) < 1e-6
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64) -> EntityType {
    EntityType::Line(Line::from_coords(x1, y1, 0.0, x2, y2, 0.0))
}

fn insert(name: &str, x: f64, y: f64) -> Insert {
    Insert::new(name, point(x, y))
}

fn has(warnings: &[String], text: &str) -> bool {
    warnings.iter().any(|w| w.contains(text))
}

fn layer_of<'a>(doc: &'a Document, g: impl Fn(&Geometry) -> bool) -> &'a dodo_core::Layer {
    let e = doc.entities().find(|e| g(&e.geometry)).expect("형상이 있다");
    doc.layer(e.layer).unwrap()
}

#[test]
fn every_generation_keeps_shape_layers_and_korean() {
    for (version, header) in VERSIONS {
        let data = bytes(&sample(version).unwrap());
        assert_eq!(&data[..6], header);
        assert!(is_dwg(&data));
        let (doc, warnings) = import(&data, "표본").unwrap_or_else(|e| panic!("{version:?}: {e}"));
        assert_eq!(doc.name, "표본");
        assert_eq!(doc.entities().len(), 8, "{version:?}: {warnings:?}");
        let g = geometries(&doc);
        let Geometry::Polyline { vertices, closed: true } = g[0] else { panic!("{version:?}: {:?}", g[0]) };
        assert_eq!(vertices.len(), 4);
        let size = g[0].bbox().max - g[0].bbox().min;
        assert!(near(size, 100.0, 60.0));
        assert!(matches!(g[1], Geometry::Circle { center, radius } if near(*center, 50.0, 30.0) && *radius == 10.0));
        let Geometry::Arc { center, radius, start, sweep } = g[2] else { panic!("{:?}", g[2]) };
        assert!(near(*center, 85.0, 45.0) && *radius == 15.0 && start.abs() < 1e-9 && (sweep - FRAC_PI_2).abs() < 1e-9);
        assert!(matches!(g[3], Geometry::Line { a, b } if near(*a, -10.0, 30.0) && near(*b, 110.0, 30.0)));
        let Geometry::Polyline { vertices, closed: false } = g[4] else { panic!("{:?}", g[4]) };
        assert!(near(vertices[0].point, 10.0, 10.0) && near(vertices[vertices.len() - 1].point, 90.0, 10.0));
        assert!(matches!(g[5], Geometry::Text { content, height, .. } if content == "도면 표본" && *height == 5.0));
        for (i, x) in [(6, 10.0), (7, 90.0)] {
            assert!(matches!(g[i], Geometry::Circle { center, radius } if near(*center, x, 50.0) && *radius == 3.0));
        }
        // 블록 안 "0" 레이어의 원은 INSERT의 레이어를 따른다.
        let names: Vec<_> = doc.entities().map(|e| doc.layer(e.layer).unwrap().name.as_str()).collect();
        assert_eq!(names, [OUTLINE, OUTLINE, OUTLINE, CENTER, OUTLINE, OUTLINE, OUTLINE, OUTLINE], "{version:?}");
        let outline = doc.layers().iter().find(|l| l.name == OUTLINE).unwrap();
        // 트루 컬러는 R2004부터 있다. 그 전에는 가장 가까운 색 번호로 저장된다.
        if version >= DxfVersion::AC1018 {
            assert_eq!(outline.color, [18, 52, 86], "{version:?}");
        }
        let center = doc.layers().iter().find(|l| l.name == CENTER).unwrap();
        assert_eq!((center.color, center.line_type), ([255, 0, 0], LineType::Center), "{version:?}");
        assert!(warnings.is_empty(), "{version:?}: {warnings:?}");
    }
}

/// R13·R14도 같은 쓰기 경로로 만들 수 있다.
#[test]
fn r13_and_r14_are_read() {
    for (version, header) in [(DxfVersion::AC1012, b"AC1012"), (DxfVersion::AC1014, b"AC1014")] {
        let data = bytes(&sample(version).unwrap());
        assert_eq!(&data[..6], header);
        let (doc, warnings) = import(&data, "").unwrap_or_else(|e| panic!("{version:?}: {e}"));
        assert_eq!(doc.entities().len(), 8, "{version:?}: {warnings:?}");
        assert!(geometries(&doc).iter().any(|g| matches!(g, Geometry::Text { content, .. } if content == "도면 표본")));
        assert_eq!(layer_of(&doc, |g| matches!(g, Geometry::Line { .. })).line_type, LineType::Center);
    }
}

/// 유니코드 이전 세대이며 쓰기 지원이 별도 경로인 R12.
#[test]
fn r12_is_read() {
    let mut source = CadDocument::with_version(DxfVersion::AC1009);
    source.header.insertion_units = 0;
    source.add_entity(line(0.0, 0.0, 30.0, 40.0)).unwrap();
    source.add_entity(EntityType::Circle(Circle::from_coords(5.0, 6.0, 0.0, 7.0))).unwrap();
    let data = bytes(&source);
    assert_eq!(&data[..6], b"AC1009");
    let (doc, warnings) = import(&data, "R12").unwrap();
    let g = geometries(&doc);
    assert!(matches!(g[0], Geometry::Line { a, b } if near(*a, 0.0, 0.0) && near(*b, 30.0, 40.0)));
    assert!(matches!(g[1], Geometry::Circle { center, radius } if near(*center, 5.0, 6.0) && *radius == 7.0));
    assert!(warnings.is_empty(), "Unitless(0)는 경고 없이 mm로 연다: {warnings:?}");
}

#[test]
fn units_scale_lengths_once() {
    for (code, scale) in [
        (1, 25.4),
        (2, 304.8),
        (4, 1.0),
        (5, 10.0),
        (6, 1000.0),
        (7, 1e6),
        (9, 0.0254),
        (10, 914.4),
        (13, 0.001),
        (14, 100.0),
    ] {
        let mut bulged = LwPolyline::new();
        bulged.add_point_with_bulge(Vector2::new(0.0, 0.0), 1.0);
        bulged.add_point(Vector2::new(2.0, 0.0));
        let mut source = with([
            EntityType::Circle(Circle::from_coords(1.0, 2.0, 0.0, 3.0)),
            EntityType::Text(Text::with_value("a", point(1.0, 0.0)).with_height(2.0).with_rotation(0.5)),
            EntityType::LwPolyline(bulged),
        ]);
        add_block(&mut source, "B", point(0.0, 0.0), [line(0.0, 0.0, 1.0, 0.0)]).unwrap();
        let array = insert("B", 0.0, 0.0).with_array(2, 1, 5.0, 0.0);
        source.add_entity(EntityType::Insert(array)).unwrap();
        source.header.insertion_units = code;
        let (doc, warnings) = open(&source);
        assert!(!has(&warnings, "단위"), "{warnings:?}");
        let g = geometries(&doc);
        let eq = |a: f64, b: f64| (a - b * scale).abs() <= 1e-9 * scale;
        assert!(matches!(g[0], Geometry::Circle { center, radius }
            if eq(center.x, 1.0) && eq(center.y, 2.0) && eq(*radius, 3.0)));
        assert!(
            matches!(g[1], Geometry::Text { height, rotation, .. } if eq(*height, 2.0) && (rotation - 0.5).abs() < 1e-9)
        );
        assert!(matches!(g[2], Geometry::Polyline { vertices, .. }
            if vertices[0].bulge == 1.0 && eq(vertices[1].point.x, 2.0)));
        assert!(matches!(g[4], Geometry::Line { a, b } if eq(a.x, 5.0) && eq(b.x, 6.0)));
    }
    for (code, text) in [(0, ""), (18, "INSUNITS 18")] {
        let mut source = with([line(0.0, 0.0, 7.0, 0.0)]);
        source.header.insertion_units = code;
        let (doc, warnings) = open(&source);
        assert!(matches!(geometries(&doc)[0], Geometry::Line { b, .. } if b.x == 7.0));
        if text.is_empty() {
            assert!(warnings.is_empty(), "INSUNITS 0은 경고 없이 mm: {warnings:?}");
        } else {
            assert!(has(&warnings, text), "{warnings:?}");
        }
    }
}

#[test]
fn layer_state_and_entity_styles() {
    let mut source = drawing(DxfVersion::AC1032);
    source.line_types.add(acadrust::tables::LineType::dashed()).unwrap();
    add_layer(&mut source, "벽", Color::Index(3), "Continuous").unwrap();
    add_layer(&mut source, "꺼짐", Color::Index(1), "Continuous").unwrap();
    add_layer(&mut source, "동결", Color::Index(1), "Continuous").unwrap();
    add_layer(&mut source, "잠금", Color::Index(5), "Dashed").unwrap();
    source.layers.get_mut("꺼짐").unwrap().turn_off();
    source.layers.get_mut("동결").unwrap().freeze();
    source.layers.get_mut("잠금").unwrap().lock();
    let styled = |x: f64, layer: &str, color| {
        let mut l = Line::from_coords(x, 0.0, 0.0, x, 1.0, 0.0);
        l.common = on(layer);
        l.common.color = color;
        EntityType::Line(l)
    };
    let rgb = Color::Rgb { r: 1, g: 2, b: 3 };
    for e in [
        styled(0.0, "벽", Color::ByLayer),
        styled(1.0, "벽", rgb),
        styled(2.0, "벽", Color::Index(1)),
        styled(3.0, "벽", Color::Index(3)),
        styled(4.0, "잠금", Color::ByLayer),
        styled(5.0, "꺼짐", Color::ByLayer),
    ] {
        source.add_entity(e).unwrap();
    }
    add_block(
        &mut source,
        "B",
        point(0.0, 0.0),
        [styled(0.0, "0", Color::ByBlock), styled(1.0, "0", Color::ByLayer), styled(2.0, "벽", Color::ByLayer)],
    )
    .unwrap();
    for (x, layer) in [(10.0, "벽"), (20.0, "동결")] {
        let mut i = insert("B", x, 0.0);
        i.common = on(layer);
        i.common.color = rgb;
        source.add_entity(EntityType::Insert(i)).unwrap();
    }
    let (doc, warnings) = open(&source);
    let at = |x: f64| layer_of(&doc, |g| matches!(g, Geometry::Line { a, .. } if a.x == x));
    assert_eq!((at(0.0).name.as_str(), at(0.0).color), ("벽", [0, 255, 0]));
    assert_eq!((at(1.0).name.as_str(), at(1.0).color), ("벽 · #010203", [1, 2, 3]));
    assert_eq!(at(2.0).color, [255, 0, 0]);
    assert_eq!(at(3.0).id, at(0.0).id, "레이어와 같은 색은 나누지 않는다");
    assert!(at(4.0).locked && at(4.0).visible && at(4.0).line_type == LineType::Hidden && !at(4.0).extrudable);
    assert!(!at(5.0).visible);
    // ByBlock은 INSERT의 색, 블록 안 "0"은 INSERT의 레이어를 따른다.
    assert_eq!((at(10.0).id, at(11.0).id, at(12.0).id), (at(1.0).id, at(0.0).id, at(0.0).id));
    // 동결 레이어에 놓은 블록은 내용이 다른 레이어여도 보이지 않는다.
    assert!((20..23).all(|x| !at(f64::from(x)).visible));
    assert!(doc.layers().iter().all(|l| l.name != "0"), "쓰지 않은 0 레이어는 옮기지 않는다");
    assert!(warnings.is_empty(), "색상 분리 레이어는 경고하지 않는다: {warnings:?}");
}

#[test]
fn reversed_normal_mirrors_arcs_and_bulges() {
    let down = Vector3::new(0.0, 0.0, -1.0);
    let mut arc = Arc::from_center_radius_angles(point(10.0, 0.0), 5.0, 0.0, FRAC_PI_2);
    arc.normal = down;
    let Geometry::Arc { center, start, sweep, .. } = one(EntityType::Arc(arc)) else { panic!() };
    assert!(near(center, -10.0, 0.0) && (start - FRAC_PI_2).abs() < 1e-9 && (sweep - FRAC_PI_2).abs() < 1e-9);
    let mut p = LwPolyline::new();
    p.add_point_with_bulge(Vector2::new(0.0, 0.0), 0.5);
    p.add_point(Vector2::new(4.0, 0.0));
    p.normal = down;
    let Geometry::Polyline { vertices, .. } = one(EntityType::LwPolyline(p)) else { panic!() };
    assert!(vertices[0].bulge == -0.5 && near(vertices[1].point, -4.0, 0.0));
}

#[test]
fn heavy_polylines_and_z_projection() {
    let mut flat = Polyline2D::new();
    for (x, y, bulge) in [(0.0, 0.0, 1.0), (4.0, 0.0, 0.0), (4.0, 5.0, 0.0)] {
        let mut v = Vertex2D::new(point(x, y));
        v.bulge = bulge;
        flat.vertices.push(v);
    }
    flat.flags.set_closed(true);
    let Geometry::Polyline { vertices, closed } = one(EntityType::Polyline2D(flat)) else { panic!() };
    assert!(closed && vertices.len() == 3 && vertices[0].bulge == 1.0);

    let mut space = Polyline3D::new();
    for (x, z) in [(0.0, 0.0), (10.0, 5.0), (20.0, 9.0)] {
        space.vertices.push(Vertex3DPolyline::new(Vector3::new(x, 1.0, z)));
    }
    let (doc, warnings) = open(&with([EntityType::Polyline3D(space)]));
    let Geometry::Polyline { vertices, closed: false } = geometries(&doc)[0] else { panic!() };
    assert!(vertices.len() == 3 && near(vertices[2].point, 20.0, 1.0));
    assert_eq!(warnings, ["Z 좌표가 있는 객체 1개를 2D 평면에 투영했습니다."]);
}

#[test]
fn curves_stay_within_tolerance() {
    let ellipse = Ellipse::from_center_axes(point(5.0, 5.0), point(40.0, 0.0), 0.5);
    let g = one(EntityType::Ellipse(ellipse));
    assert!(g.is_closed());
    for i in 0..360 {
        let t = f64::from(i).to_radians();
        assert!(g.distance(Vec2::new(5.0 + 40.0 * t.cos(), 5.0 + 20.0 * t.sin())) < 0.011);
    }
    let fit = [(0.0, 0.0), (10.0, 10.0), (20.0, 0.0), (30.0, 10.0)];
    let spline = Spline::from_fit_points(fit.map(|(x, y)| point(x, y)).to_vec());
    let g = one(EntityType::Spline(spline));
    assert!(matches!(&g, Geometry::Polyline { vertices, .. } if vertices.len() > 10), "곡선으로 잇는다");
    assert!(fit.iter().all(|&(x, y)| g.distance(Vec2::new(x, y)) < 1e-6));
}

#[test]
fn text_controls_and_attachment() {
    let g = one(EntityType::Text(Text::with_value("%%c12 한글", point(1.0, 2.0)).with_height(3.0)));
    assert!(
        matches!(&g, Geometry::Text { content, position, .. } if content == "Ø12 한글" && near(*position, 1.0, 2.0))
    );
    let mut m = MText::with_value(r"{\fMalgun Gothic|b0;첫 줄}\P둘째", point(10.0, 20.0)).with_height(2.0);
    m.attachment_point = AttachmentPoint::TopLeft;
    let g = one(EntityType::MText(Box::new(m)));
    let Geometry::Text { content, position, .. } = &g else { panic!() };
    assert_eq!(content, "첫 줄\n둘째");
    assert!(near(*position, 10.0, 18.0), "첫 줄 기준선은 위쪽 기준점보다 글자 높이만큼 아래다");
}

#[test]
fn hatch_becomes_closed_construction_boundaries() {
    let mut outer = BoundaryPath::external();
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    for i in 0..4 {
        let at = |(x, y): (f64, f64)| Vector2::new(x, y);
        outer.add_edge(BoundaryEdge::Line(LineEdge { start: at(square[i]), end: at(square[(i + 1) % 4]) }));
    }
    let mut inner = BoundaryPath::new();
    inner.add_edge(BoundaryEdge::CircularArc(CircularArcEdge {
        center: Vector2::new(5.0, 5.0),
        radius: 2.0,
        start_angle: 0.0,
        end_angle: TAU,
        counter_clockwise: true,
    }));
    let mut hatch = Hatch::solid();
    hatch.add_path(outer);
    hatch.add_path(inner);
    let (doc, warnings) = open(&with([EntityType::Hatch(Box::new(hatch))]));
    assert_eq!(doc.entities().len(), 2);
    assert!(doc.entities().all(|e| e.construction && e.geometry.is_closed()));
    let size = |i: usize| geometries(&doc)[i].bbox().max - geometries(&doc)[i].bbox().min;
    assert!(near(size(0), 10.0, 10.0) && near(size(1), 4.0, 4.0));
    assert!(warnings.is_empty(), "해치 경계 정상 변환은 경고하지 않는다: {warnings:?}");
}

#[test]
fn solid_and_face_corner_order() {
    // SOLID의 저장 순서 0-1-2-3을 그대로 이으면 나비 모양이 된다.
    let corners = [point(0.0, 0.0), point(10.0, 0.0), point(0.0, 5.0), point(10.0, 5.0)];
    let [a, b, c, d] = corners;
    let points = |g: Geometry| match g {
        Geometry::Polyline { vertices, closed: true } => vertices.iter().map(|v| v.point).collect::<Vec<_>>(),
        g => panic!("{g:?}"),
    };
    let expected = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 5.0), Vec2::new(0.0, 5.0)];
    assert_eq!(points(one(EntityType::Solid(Solid::new(a, b, c, d)))), expected);
    assert_eq!(points(one(EntityType::Face3D(Face3D::new(a, b, d, c)))), expected);
    assert_eq!(points(one(EntityType::Solid(Solid::triangle(a, b, c)))).len(), 3);
    assert_eq!(points(one(EntityType::Face3D(Face3D::triangle(a, b, c)))).len(), 3);
}

#[test]
fn insert_transform_order_and_arrays() {
    let mut source = drawing(DxfVersion::AC1032);
    add_block(
        &mut source,
        "자식",
        point(1.0, 0.0),
        [line(1.0, 0.0, 2.0, 0.0), EntityType::Circle(Circle::from_coords(1.0, 0.0, 0.0, 1.0))],
    )
    .unwrap();
    add_block(&mut source, "부모", point(0.0, 0.0), [EntityType::Insert(insert("자식", 10.0, 0.0))]).unwrap();
    let place = insert("부모", 100.0, 0.0).with_scale(2.0, 2.0, 2.0).with_rotation(FRAC_PI_2);
    source.add_entity(EntityType::Insert(place.with_array(2, 2, 50.0, 30.0))).unwrap();
    source.add_entity(EntityType::Insert(insert("자식", 0.0, -100.0).with_scale(3.0, 1.0, 1.0))).unwrap();
    source.add_entity(EntityType::Insert(insert("자식", 0.0, -200.0).with_scale(-1.0, 1.0, 1.0))).unwrap();
    let (doc, warnings) = open(&source);
    let g = geometries(&doc);
    assert_eq!(g.len(), 12);
    // 기준점 차감 → 축척 2 → 90° 회전 → 삽입. 배열 간격은 축척을 따르지 않고 회전만 따른다.
    let starts: Vec<_> = g[..8]
        .iter()
        .filter_map(|g| match g {
            Geometry::Line { a, b } => {
                assert!(near(*b - *a, 0.0, 2.0));
                Some(*a)
            }
            _ => None,
        })
        .collect();
    for (x, y) in [(100.0, 20.0), (100.0, 70.0), (70.0, 20.0), (70.0, 70.0)] {
        assert!(starts.iter().any(|p| near(*p, x, y)), "{x},{y}: {starts:?}");
    }
    assert!(matches!(g[1], Geometry::Circle { radius, .. } if (radius - 2.0).abs() < 1e-9));
    assert!(matches!(g[9], Geometry::Polyline { closed: true, .. }), "비균일 축척의 원은 곡선으로 근사한다");
    assert!(near(g[9].bbox().max, 3.0, -99.0));
    assert!(matches!(g[10], Geometry::Line { b, .. } if near(*b, -1.0, -200.0)));
    assert!(warnings.is_empty(), "비균일 곡선 근사는 경고하지 않는다: {warnings:?}");
}

#[test]
fn cycles_and_depth_skip_only_that_reference() {
    let mut source = drawing(DxfVersion::AC1032);
    let nested = |name: &str| EntityType::Insert(insert(name, 0.0, 0.0));
    add_block(&mut source, "A", point(0.0, 0.0), [line(0.0, 0.0, 1.0, 0.0), nested("B")]).unwrap();
    add_block(&mut source, "B", point(0.0, 0.0), [line(0.0, 0.0, 2.0, 0.0), nested("A")]).unwrap();
    source.add_entity(nested("A")).unwrap();
    source.add_entity(nested("B")).unwrap();
    let (doc, warnings) = open(&source);
    assert_eq!(doc.entities().len(), 4, "형제의 같은 블록 재사용은 허용한다");
    assert_eq!(warnings, ["순환 참조 블록 2개를 건너뛰었습니다."]);

    let mut source = drawing(DxfVersion::AC1032);
    for i in 1..=10 {
        let mut items = vec![line(0.0, 0.0, f64::from(i), 0.0)];
        if i < 10 {
            items.push(nested(&format!("L{}", i + 1)));
        }
        add_block(&mut source, &format!("L{i}"), point(0.0, 0.0), items).unwrap();
    }
    source.add_entity(nested("L1")).unwrap();
    let (doc, warnings) = open(&source);
    assert_eq!(doc.entities().len(), 8);
    assert_eq!(warnings, ["8단계를 넘는 블록 1개를 건너뛰었습니다."]);
}

#[test]
fn exploding_arrays_are_refused() {
    let mut source = drawing(DxfVersion::AC1032);
    add_block(&mut source, "B", point(0.0, 0.0), [line(0.0, 0.0, 1.0, 0.0)]).unwrap();
    source.add_entity(EntityType::Insert(insert("B", 0.0, 0.0).with_array(30_000, 30_000, 1.0, 1.0))).unwrap();
    assert!(message(import(&bytes(&source), "")).contains("너무 커서"));
    // 단계마다 열 배씩 불어나는 중첩도 전체 예산에서 멈춘다.
    let mut source = drawing(DxfVersion::AC1032);
    add_block(&mut source, "L0", point(0.0, 0.0), [line(0.0, 0.0, 1.0, 0.0)]).unwrap();
    for i in 1..8 {
        let items = (0..10).map(|x| EntityType::Insert(insert(&format!("L{}", i - 1), f64::from(x), 0.0)));
        add_block(&mut source, &format!("L{i}"), point(0.0, 0.0), items).unwrap();
    }
    source.add_entity(EntityType::Insert(insert("L7", 0.0, 0.0))).unwrap();
    assert!(message(import(&bytes(&source), "")).contains("너무 커서"));
}

fn dimension(block: &str) -> EntityType {
    let mut d = DimensionLinear::rotated(point(0.0, 0.0), point(30.0, 40.0), 0.0);
    d.definition_point = point(30.0, 60.0);
    d.base.definition_point = d.definition_point;
    d.base.block_name = block.into();
    EntityType::Dimension(Box::new(Dimension::Linear(d)))
}

#[test]
fn dimension_uses_its_block_or_definition_points() {
    let mut source = drawing(DxfVersion::AC1032);
    let label = Text::with_value("30", point(12.0, 61.0)).with_height(2.0);
    let picture = [
        line(0.0, 60.0, 30.0, 60.0),
        EntityType::Text(label),
        EntityType::Point(Point::new()),
        EntityType::Solid(Solid::triangle(point(0.0, 60.0), point(3.0, 61.0), point(3.0, 59.0))),
    ];
    add_block(&mut source, "*D1", point(0.0, 0.0), picture).unwrap();
    source.add_entity(dimension("*D1")).unwrap();
    let (doc, warnings) = open(&source);
    assert_eq!(doc.entities().len(), 3, "표시 블록만 펼치고 정의점으로 다시 그리지 않는다");
    assert!(doc.entities().all(|e| e.construction && !matches!(e.geometry, Geometry::Dimension { .. })));
    assert!(warnings.is_empty(), "치수 블록 전개는 경고하지 않는다: {warnings:?}");

    let (doc, _) = open(&with([dimension("")]));
    let d = doc.entities().find(|e| matches!(e.geometry, Geometry::Dimension { .. })).unwrap();
    let Geometry::Dimension { dimension: DimensionKind::Linear { a, b, .. }, .. } = d.geometry else { panic!() };
    assert!(near(a, 0.0, 60.0) && near(b, 30.0, 60.0), "수평 치수는 대각선이 아니라 수평 거리를 잰다");
    assert_eq!(d.geometry.dimension_label().unwrap(), "30.00");
    assert_eq!(doc.entities().len(), 3, "치수와 치수 보조선 둘");
}

#[test]
fn radial_and_angular_dimensions_are_redrawn() {
    let radius = Dimension::Radius(DimensionRadius::new(point(0.0, 0.0), point(6.0, 8.0)));
    let g = one(EntityType::Dimension(Box::new(radius)));
    assert_eq!(g.dimension_label().unwrap(), "R10.00");
    let mut angle = DimensionAngular3Pt::new(point(0.0, 0.0), point(10.0, 0.0), point(0.0, 10.0));
    for (on_arc, label) in [(point(5.0, 5.0), "90.00°"), (point(-5.0, -5.0), "270.00°")] {
        angle.definition_point = on_arc;
        angle.base.definition_point = on_arc;
        let g = one(EntityType::Dimension(Box::new(Dimension::Angular3Pt(angle.clone()))));
        assert_eq!(g.dimension_label().unwrap(), label);
    }
    let mut lines = DimensionAngular2Ln::new(point(0.0, 0.0), point(10.0, 0.0), point(10.0, 10.0));
    for (on_arc, label) in [(point(9.0, 3.0), "45.00°"), (point(0.0, 9.0), "135.00°"), (point(-9.0, -3.0), "45.00°")]
    {
        lines.dimension_arc = on_arc;
        let g = one(EntityType::Dimension(Box::new(Dimension::Angular2Ln(lines.clone()))));
        assert_eq!(g.dimension_label().unwrap(), label, "{on_arc:?}");
        assert!(g.distance(Vec2::new(on_arc.x, on_arc.y)) < 1e-6, "치수 호가 지정한 점을 지난다");
    }
    let mut diameter = DimensionDiameter::new(point(-5.0, 0.0), point(5.0, 0.0));
    diameter.base.set_text_override(Some("4-<> 관통".into()));
    let (doc, _) = open(&with([EntityType::Dimension(Box::new(Dimension::Diameter(diameter)))]));
    assert!(doc.entities().any(|e| e.geometry.dimension_label().as_deref() == Some("4-Ø10.00 관통")));
}

#[test]
fn leader_is_an_open_path() {
    let leader = Leader::from_vertices(vec![point(0.0, 0.0), point(5.0, 5.0), point(15.0, 5.0)]);
    let g = one(EntityType::Leader(leader));
    assert!(matches!(g, Geometry::Polyline { vertices, closed: false } if vertices.len() == 3));
}

#[test]
fn unsupported_objects_are_counted() {
    let items = || [EntityType::Point(Point::new()), EntityType::Point(Point::new()), EntityType::Ray(Ray::default())];
    let (doc, warnings) = open(&with(items().into_iter().chain([line(0.0, 0.0, 1.0, 0.0)])));
    assert_eq!(doc.entities().len(), 1);
    assert_eq!(warnings, ["지원하지 않는 객체 3개를 건너뛰었습니다. (POINT 2개, RAY 1개)"]);
    // 미지원 객체뿐인 모형 공간은 배치 공간으로 바꾸지 않고 실패한다.
    let mut source = with(items());
    source.add_paper_space_entity(line(0.0, 0.0, 1.0, 0.0)).unwrap();
    assert_eq!(message(import(&bytes(&source), "")), "표시할 수 있는 객체가 없습니다.");
}

#[test]
fn paper_space_is_a_fallback_only() {
    let mut source = drawing(DxfVersion::AC1032);
    for (name, x) in [("배치 가", 3.0), ("배치 나", 4.0)] {
        source.add_layout(name).unwrap();
        source.add_entity_to_layout(line(0.0, 0.0, x, 0.0), name).unwrap();
    }
    let (doc, warnings) = open(&source);
    assert_eq!(doc.entities().len(), 1, "첫 배치 하나만 연다");
    assert!(matches!(geometries(&doc)[0], Geometry::Line { b, .. } if b.x == 3.0));
    assert_eq!(warnings, ["모형 공간이 비어 배치 공간(Paper Space)을 열었습니다."]);
    source.add_entity(line(0.0, 0.0, 9.0, 0.0)).unwrap();
    let (doc, warnings) = open(&source);
    assert!(doc.entities().len() == 1 && matches!(geometries(&doc)[0], Geometry::Line { b, .. } if b.x == 9.0));
    assert!(warnings.is_empty());
    // 내용이 전혀 없는 도면은 빈 문서로 연다.
    let (doc, _) = open(&drawing(DxfVersion::AC1032));
    assert!(doc.entities().len() == 0 && doc.active_layer().is_some());
}

#[test]
fn rejects_what_is_not_dwg() {
    assert!(!is_dwg(b"AC10") && is_dwg(b"AC1015") && !is_dwg(b"AC2015") && !is_dwg(b""));
    assert_eq!(message(import(b"", "")), "파일이 비어 있습니다.");
    for data in [&b"AC10"[..], b"0\nSECTION\n", b"{\"format\":\"dodocad\"}", &[0xFF; 64]] {
        assert_eq!(message(import(data, "")), "DWG 파일이 아닙니다.");
    }
    assert_eq!(message(import(b"AC1099 unknown version", "")), "지원하지 않는 DWG 버전입니다.");
    let mut huge = b"AC1032".to_vec();
    huge.resize(json_io::MAX_INPUT_BYTES + 1, 0);
    assert_eq!(message(import(&huge, "")), "128 MiB 이하 파일을 선택하세요.");
}

/// 어느 지점에서 끊겨도 패닉 없이 실패하고, 열렸다면 유효한 문서여야 한다.
#[test]
fn truncated_and_corrupted_files_never_panic() {
    for (version, _) in VERSIONS {
        let data = bytes(&sample(version).unwrap());
        assert!(import(&data[..6], "").is_err(), "{version:?}: 머리글만 있는 파일");
        assert!(import(&data[..data.len() / 2], "").is_err(), "{version:?}: 절반에서 끊긴 파일");
        for i in 1..12 {
            let _ = import(&data[..data.len() * i / 12], "");
            let mut broken = data.clone();
            let at = data.len() * i / 12;
            let end = (at + 64).min(broken.len());
            broken[at..end].iter_mut().for_each(|b| *b ^= 0xA5);
            if let Ok((doc, _)) = import(&broken, "") {
                assert!(doc.index_is_consistent());
            }
        }
    }
}

#[test]
fn invisible_objects_and_attributes() {
    let mut hidden = Line::from_coords(0.0, 0.0, 0.0, 5.0, 0.0, 0.0);
    hidden.common.invisible = true;
    let (doc, warnings) = open(&with([EntityType::Line(hidden), line(0.0, 0.0, 1.0, 0.0)]));
    assert_eq!(doc.entities().len(), 1);
    assert!(warnings.is_empty(), "숨겨진 객체 제외는 경고하지 않는다: {warnings:?}");

    let mut source = drawing(DxfVersion::AC1032);
    add_block(&mut source, "표제", point(0.0, 0.0), [line(0.0, 0.0, 9.0, 0.0)]).unwrap();
    let mut i = insert("표제", 50.0, 0.0).with_scale(2.0, 2.0, 2.0);
    let mut a = AttributeEntity::new("도번".into(), "A-101".into());
    a.insertion_point = point(52.0, 1.0);
    a.height = 2.5;
    i.attributes.push(a);
    source.add_entity(EntityType::Insert(i)).unwrap();
    let (doc, _) = open(&source);
    let text = geometries(&doc).into_iter().find(|g| matches!(g, Geometry::Text { .. })).unwrap().clone();
    assert!(matches!(text, Geometry::Text { position, height, content, .. }
        if near(position, 52.0, 1.0) && height == 2.5 && content == "A-101"));
}

/// 권리를 확인한 외부 표본을 직접 지정해 검사한다: `DWG_SAMPLES=폴더 cargo test … -- --ignored --nocapture`.
#[test]
#[ignore = "외부 표본 폴더가 필요하다"]
fn external_samples() {
    let folder = std::env::var("DWG_SAMPLES").expect("DWG_SAMPLES 폴더");
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("dwg")) {
            continue;
        }
        let data = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        let version = String::from_utf8_lossy(&data[..6]);
        match import(&data, &name) {
            Ok((doc, warnings)) => {
                assert!(doc.index_is_consistent());
                let (n, layers) = (doc.entities().len(), doc.layers().len());
                println!("{version} {name}: 객체 {n}개, 레이어 {layers}개, 범위 {:?}, {warnings:?}", doc.bounds());
            }
            Err(e) => println!("{version} {name}: 실패 — {e}"),
        }
    }
}

#[test]
fn text_alignment_and_mif_korean_escapes() {
    let mut center = Text::with_value("CENTER", point(0.0, 0.0)).with_height(2.0);
    center.horizontal_alignment = TextHorizontalAlignment::Center;
    center.vertical_alignment = TextVerticalAlignment::Baseline;
    center.alignment_point = Some(point(100.0, 50.0));
    let mut right = Text::with_value("RIGHT", point(0.0, 0.0)).with_height(2.0);
    right.horizontal_alignment = TextHorizontalAlignment::Right;
    right.vertical_alignment = TextVerticalAlignment::Baseline;
    right.alignment_point = Some(point(100.0, 40.0));
    let mut aligned = Text::with_value("FIT", point(10.0, 10.0)).with_height(5.0);
    aligned.horizontal_alignment = TextHorizontalAlignment::Aligned;
    aligned.alignment_point = Some(point(20.0, 10.0));
    let mif = Text::with_value(r"\M+3B0A1\M+3B3AA \u+0041", point(0.0, 0.0)).with_height(2.0);
    let (doc, _) = open(&with([
        EntityType::Text(center),
        EntityType::Text(right),
        EntityType::Text(aligned),
        EntityType::Text(mif),
    ]));
    let g = geometries(&doc);
    let Geometry::Text { position: cpos, .. } = g[0] else { panic!() };
    assert!(cpos.x < 100.0 && (cpos.y - 50.0).abs() < 1e-6, "center shifted left: {cpos:?}");
    let Geometry::Text { position: rpos, .. } = g[1] else { panic!() };
    assert!(rpos.x < cpos.x && (rpos.y - 40.0).abs() < 1e-6, "right shifted left of anchor: {rpos:?}");
    let Geometry::Text { position: apos, height, .. } = g[2] else { panic!() };
    assert!(near(*apos, 10.0, 10.0) && *height > 0.0, "aligned keeps anchor");
    let Geometry::Text { content, .. } = g[3] else { panic!() };
    assert_eq!(content, "가나 A");
}

#[test]
fn extended_linetypes_and_dark_truecolor_visibility() {
    let mut source = drawing(DxfVersion::AC1032);
    for name in ["PHANTOM", "CENTER2", "HIDDEN2", "ACAD_ISO02W100"] {
        let mut lt = acadrust::tables::LineType::new(name);
        lt.description = name.into();
        let _ = source.line_types.add(lt);
    }
    add_layer(&mut source, "환상선", Color::Index(2), "PHANTOM").unwrap();
    add_layer(&mut source, "중심2", Color::Index(1), "CENTER2").unwrap();
    add_layer(&mut source, "숨은2", Color::Index(3), "HIDDEN2").unwrap();
    add_layer(&mut source, "ISO숨은", Color::Index(4), "ACAD_ISO02W100").unwrap();
    let dark = Color::Rgb { r: 0, g: 0, b: 0 };
    let mut l_dark = Line::from_coords(0.0, 0.0, 0.0, 5.0, 0.0, 0.0);
    l_dark.common.color = dark;
    for (i, lname) in ["환상선", "중심2", "숨은2", "ISO숨은"].iter().enumerate() {
        let mut l = Line::from_coords(0.0, i as f64 + 1.0, 0.0, 10.0, i as f64 + 1.0, 0.0);
        l.common = on(lname);
        source.add_entity(EntityType::Line(l)).unwrap();
    }
    source.add_entity(EntityType::Line(l_dark)).unwrap();
    let (doc, warnings) = open(&source);
    assert!(!has(&warnings, "지원하지 않는 선종"), "{warnings:?}");
    let lt_of = |name: &str| doc.layers().iter().find(|l| l.name == name).unwrap().line_type;
    assert_eq!(lt_of("환상선"), LineType::Center);
    assert_eq!(lt_of("중심2"), LineType::Center);
    assert_eq!(lt_of("숨은2"), LineType::Hidden);
    assert_eq!(lt_of("ISO숨은"), LineType::Hidden);
    let dark_layer = layer_of(&doc, |g| matches!(g, Geometry::Line { a, .. } if a.y.abs() < 1e-9));
    assert!(
        dark_layer.color[0] > 100 && dark_layer.color[1] > 100,
        "검정 TrueColor가 밝게 보정됨: {:?}",
        dark_layer.color
    );
}

#[test]
fn table_multileader_mline_and_case_insensitive_block() {
    let mut source = drawing(DxfVersion::AC1032);
    // 1. MLine
    let mut mline = MLine::new();
    mline.vertices = vec![
        MLineVertex::new(point(0.0, 0.0)),
        MLineVertex::new(point(10.0, 0.0)),
        MLineVertex::new(point(10.0, 10.0)),
    ];
    source.add_entity(EntityType::MLine(mline)).unwrap();
    // 2. MultiLeader
    let mut ml = MultiLeader::new();
    let mut root = LeaderRoot::new(0);
    root.connection_point = point(10.0, 10.0);
    root.direction = Vector3::new(1.0, 0.0, 0.0);
    root.landing_distance = 5.0;
    let mut ll = LeaderLine::new(0);
    ll.points = vec![point(0.0, 0.0), point(10.0, 10.0)];
    root.lines.push(ll);
    ml.context.leader_roots.push(root);
    ml.context.has_text_contents = true;
    ml.context.text_string = r"{\fMalgun Gothic;주석}".into();
    ml.context.text_location = point(16.0, 10.0);
    ml.context.text_height = 3.0;
    source.add_entity(EntityType::MultiLeader(Box::new(ml))).unwrap();
    // 3. Table without cached block (fallback grid + cell text)
    let mut tb = Table::new(point(30.0, 20.0), 2, 2);
    tb.columns[0].width = 10.0;
    tb.columns[1].width = 20.0;
    tb.rows[0].height = 5.0;
    tb.rows[1].height = 5.0;
    tb.rows[0].cells[0].contents.push(CellContent::text("NO"));
    tb.rows[0].cells[1].contents.push(CellContent::text("품명"));
    source.add_entity(EntityType::Table(Box::new(tb))).unwrap();
    // 4. Case-insensitive block lookup
    add_block(&mut source, "MyBlock", point(0.0, 0.0), [line(0.0, 0.0, 4.0, 0.0)]).unwrap();
    source.add_entity(EntityType::Insert(insert("myblock", 50.0, 0.0))).unwrap();

    let (doc, warnings) = open(&source);
    assert!(!has(&warnings, "지원하지 않는 객체"), "{warnings:?}");
    let g = geometries(&doc);
    assert!(g.iter().any(|x| matches!(x, Geometry::Text { content, .. } if content == "주석")));
    assert!(g.iter().any(|x| matches!(x, Geometry::Text { content, .. } if content == "품명")));
    assert!(g.iter().any(|x| matches!(x, Geometry::Line { a, b } if near(*a, 50.0, 0.0) && near(*b, 54.0, 0.0))));
}
