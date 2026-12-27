//! v0.2에서 추가한 DXF 유형. 유형마다 최소 도면과 오류 입력을 검사한다.

use dodo_core::*;
use std::f64::consts::PI;

/// 기준 시편의 허용 편차(mm).
const DEVIATION: f64 = 0.05;

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// `"코드 값|코드 값"`을 그룹 코드 줄로 바꾼다.
fn pairs(text: &str) -> String {
    text.split('|')
        .map(|p| p.trim_start().split_once(' ').unwrap_or_else(|| panic!("{p:?}")))
        .map(|(c, v)| format!("{c}\n{v}\n"))
        .collect()
}

fn file(version: &str, units: i32, blocks: &[(&str, &str)], entities: &[&str]) -> Vec<u8> {
    let mut out = pairs(&format!("0 SECTION|2 HEADER|9 $ACADVER|1 {version}|9 $INSUNITS|70 {units}|0 ENDSEC"));
    out += &pairs("0 SECTION|2 BLOCKS");
    for (head, body) in blocks {
        out += &pairs(&format!("0 BLOCK|8 0|{head}"));
        if !body.is_empty() {
            out += &pairs(body);
        }
        out += &pairs("0 ENDBLK|8 0");
    }
    out += &pairs("0 ENDSEC|0 SECTION|2 ENTITIES");
    entities.iter().for_each(|e| out += &pairs(e));
    (out + &pairs("0 ENDSEC|0 EOF")).into_bytes()
}

fn read(blocks: &[(&str, &str)], entities: &[&str]) -> (Document, Vec<String>) {
    dxf_io::import(&file("AC1021", 4, blocks, entities), "시험").unwrap()
}
fn shapes(doc: &Document) -> Vec<Geometry> {
    doc.entities().map(|e| e.geometry.clone()).collect()
}
fn only(blocks: &[(&str, &str)], entity: &str) -> Geometry {
    let (doc, warnings) = read(blocks, &[entity]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let g = shapes(&doc);
    assert_eq!(g.len(), 1, "{g:?}");
    g[0].clone()
}
fn vertices(g: &Geometry) -> (Vec<Vec2>, bool) {
    let Geometry::Polyline { vertices, closed } = g else { panic!("폴리선이 아님: {g:?}") };
    (vertices.iter().map(|v| v.point).collect(), *closed)
}
/// 폴리선을 촘촘히 훑어 이상적인 곡선과의 최대 편차를 구한다.
fn deviation(g: &Geometry, error: impl Fn(Vec2) -> f64) -> f64 {
    g.segments().iter().flat_map(|s| (0..=8).map(|i| s.point_at(f64::from(i) / 8.0))).map(error).fold(0.0, f64::max)
}

// ── INSERT ────────────────────────────────────────────────

#[test]
fn insert_applies_base_scale_rotation_and_position() {
    let block = [("2 부품|10 1|20 2", "0 LINE|8 A|10 1|20 2|11 4|21 2|0 LINE|8 A|10 1|20 2|11 1|21 3")];
    let (doc, warnings) = read(&block, &["0 INSERT|8 A|2 부품|10 100|20 50|41 2|42 3|50 90"]);
    assert!(warnings.is_empty(), "{warnings:?}");
    for (g, end) in shapes(&doc).iter().zip([v(100.0, 56.0), v(97.0, 50.0)]) {
        let Geometry::Line { a, b } = g else { panic!() };
        assert!(a.distance(v(100.0, 50.0)) < 1e-9 && b.distance(end) < 1e-9, "{g:?}");
    }
}

#[test]
fn insert_array_rotates_with_block_and_reuses_it() {
    let block = [("2 HOLE", "0 CIRCLE|8 A|10 0|20 0|40 2")];
    let array = "0 INSERT|8 A|2 hole|10 10|20 20|50 90|70 3|71 2|44 30|45 7";
    let (doc, _) = read(&block, &[array, "0 INSERT|8 A|2 HOLE|10 -50|20 0"]);
    let centers: Vec<Vec2> = shapes(&doc)
        .iter()
        .map(|g| match g {
            Geometry::Circle { center, radius } => {
                assert!((radius - 2.0).abs() < 1e-12);
                *center
            }
            g => panic!("{g:?}"),
        })
        .collect();
    assert_eq!(centers.len(), 7);
    for (i, c) in centers[..6].iter().enumerate() {
        let (row, column) = ((i / 3) as f64, (i % 3) as f64);
        assert!(c.distance(v(10.0 - 7.0 * row, 20.0 + 30.0 * column)) < 1e-9, "{i}: {c}");
    }
    assert_eq!(centers[6], v(-50.0, 0.0));
}

#[test]
fn nested_inserts_compose_and_inherit_layer_zero() {
    let blocks = [
        ("2 IN", "0 LINE|8 0|10 0|20 0|11 1|21 0|0 LINE|8 고정|10 0|20 0|11 0|21 1"),
        ("2 OUT", "0 INSERT|8 0|2 IN|10 5|20 0|50 90"),
    ];
    let (doc, _) = read(&blocks, &["0 INSERT|8 배치|2 OUT|10 100|20 0|41 2|42 2|50 90"]);
    let e: Vec<_> = doc.entities().collect();
    let name = |i: usize| doc.layer(e[i].layer).unwrap().name.as_str();
    assert_eq!((name(0), name(1)), ("배치", "고정"));
    let Geometry::Line { a, b } = &e[0].geometry else { panic!() };
    assert!(a.distance(v(100.0, 10.0)) < 1e-9 && b.distance(v(98.0, 10.0)) < 1e-9, "{a} {b}");
}

/// 비균일 배율의 원은 타원이 되고, 단위 변환 뒤의 mm에서 오차를 지킨다. 반사된 블록도 그대로 놓인다.
#[test]
fn non_uniform_and_mirrored_scale() {
    let block = [("2 C", "0 CIRCLE|8 A|10 0|20 0|40 1")];
    let bytes = file("AC1021", 6, &block, &["0 INSERT|8 A|2 C|10 0|20 0|41 2|42 0.5"]);
    let g = shapes(&dxf_io::import(&bytes, "").unwrap().0)[0].clone();
    let (points, closed) = vertices(&g);
    assert!(closed && points.len() > 100);
    assert!((g.bbox().size() - v(4000.0, 1000.0)).length() < DEVIATION);
    for w in points.windows(2) {
        // 현의 중점에서 같은 방향의 곡선까지.
        let mid = (w[0] + w[1]) * 0.5;
        let k = v(mid.x / 2000.0, mid.y / 500.0).length();
        assert!((mid / k).distance(mid) < DEVIATION);
    }
    let block = [("2 T", "0 TEXT|8 A|10 0|20 0|40 2|1 가나|0 ARC|8 A|10 0|20 0|40 5|50 0|51 90")];
    let (doc, _) = read(&block, &["0 INSERT|8 A|2 T|10 100|20 0|41 -1"]);
    let g = shapes(&doc);
    assert!(matches!(&g[0], Geometry::Text { position, rotation, .. }
        if position.distance(v(96.0, 0.0)) < 1e-9 && rotation.abs() < 1e-9));
    assert!(g[1].distance(v(100.0 - 5.0 * 0.5f64.sqrt(), 5.0 * 0.5f64.sqrt())) < 1e-9);
}

/// 중첩은 8단계까지 펼치고, 넘거나 순환하거나 정의가 없는 분기만 버린다.
#[test]
fn insert_depth_cycles_and_missing_blocks() {
    let names: Vec<String> = (1..=9).map(|i| format!("2 B{i}")).collect();
    let bodies: Vec<String> = (1..=9)
        .map(|i| {
            let next = if i < 9 { format!("|0 INSERT|8 A|2 B{}|10 0|20 0", i + 1) } else { String::new() };
            format!("0 LINE|8 A|10 0|20 {i}|11 1|21 {i}{next}")
        })
        .collect();
    let blocks: Vec<_> = names.iter().map(String::as_str).zip(bodies.iter().map(String::as_str)).collect();
    let (doc, warnings) = read(&blocks, &["0 INSERT|8 A|2 B1|10 0|20 0"]);
    assert_eq!(doc.entities().len(), 8);
    assert!(warnings.len() == 1 && warnings[0].contains("'B9'") && warnings[0].contains("8단계"), "{warnings:?}");
    let (doc, warnings) = read(&blocks, &["0 INSERT|8 A|2 B2|10 0|20 0"]);
    assert_eq!((doc.entities().len(), warnings.len()), (8, 0));

    let blocks = [
        ("2 A", "0 LINE|8 A|10 0|20 0|11 1|21 0|0 INSERT|8 A|2 B|10 0|20 0"),
        ("2 B", "0 LINE|8 A|10 0|20 1|11 1|21 1|0 INSERT|8 A|2 A|10 0|20 0"),
    ];
    let (doc, warnings) = read(&blocks, &["0 INSERT|8 A|2 A|10 0|20 0", "0 INSERT|8 A|2 없음|10 0|20 0"]);
    assert_eq!(doc.entities().len(), 2);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("순환 참조")));
    assert!(warnings.iter().any(|w| w.contains("'없음'") && w.contains("정의가 없어")));
}

/// 작은 파일이 기하급수적으로 불어나도 제한된 시간과 메모리 안에서 끝난다.
#[test]
fn exponential_blocks_are_bounded() {
    let body = |next: &str| format!("0 INSERT|8 A|2 {next}|10 0|20 0|70 30000|71 30000|44 1|45 1");
    let (a, b) = (body("B"), body("C"));
    let blocks = [("2 A", a.as_str()), ("2 B", b.as_str()), ("2 C", "0 LINE|8 A|10 0|20 0|11 1|21 0")];
    let (doc, warnings) = read(&blocks, &["0 INSERT|8 A|2 A|10 0|20 0"]);
    assert!(doc.entities().len() <= 1_000_000);
    assert!(warnings.iter().any(|w| w.contains("너무 커서")), "{warnings:?}");
}

// ── MTEXT ─────────────────────────────────────────────────

/// 버전별 문자열 부호화가 달라도 본문·줄바꿈·이스케이프가 하나의 문자로 남는다.
#[test]
fn mtext_becomes_one_multiline_text() {
    let entity = r"0 MTEXT|8 주석|10 10|20 20|40 2.5|71 1|3 {\fMalgun Gothic\b0;재질 \H2x;SS400}\P둘째 \{괄호\} C:\\d|1 rawing\P끝\~줄|50 0";
    let expected = "재질 SS400\n둘째 {괄호} C:\\drawing\n끝\u{A0}줄";
    for version in ["AC1015", "AC1021", "AC1032"] {
        // 이 시편의 글꼴 인자는 `|` 대신 공백을 써 시험용 구분자와 겹치지 않게 했다.
        let (doc, warnings) = dxf_io::import(&file(version, 4, &[], &[entity]), "").unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        let g = shapes(&doc);
        let Geometry::Text { position, height, rotation, content } = &g[0] else { panic!("{g:?}") };
        assert_eq!((g.len(), content.as_str(), *height, *rotation), (1, expected, 2.5, 0.0), "{version}");
        assert!(position.distance(v(10.0, 17.5)) < 1e-9, "왼쪽 위 기준점에서 첫 줄 기준선으로 옮긴다");
        assert_eq!(doc.layers()[0].name, "주석");
    }
    let escaped = only(&[], r"0 MTEXT|8 A|10 0|20 0|40 1|71 7|1 \U+D55C\U+AE00|11 0|21 1");
    let Geometry::Text { content, rotation, position, .. } = escaped else { panic!() };
    assert!(content == "한글" && (rotation - PI / 2.0).abs() < 1e-9 && position.length() < 1e-9);
}

// ── ELLIPSE ───────────────────────────────────────────────

#[test]
fn full_ellipse_is_closed_and_extrudes() {
    let g = only(&[], "0 ELLIPSE|8 A|10 5|20 3|11 40|21 0|40 0.5|41 0|42 6.283185307");
    let (points, closed) = vertices(&g);
    assert!(closed && points[0].distance(points[points.len() - 1]) > 0.1, "끝점을 중복하지 않는다");
    let error = |p: Vec2| {
        let d = p - v(5.0, 3.0);
        let k = v(d.x / 40.0, d.y / 20.0).length();
        (d / k).distance(d)
    };
    assert!(deviation(&g, error) <= DEVIATION);

    let mut ed = Editor::new(read(&[], &["0 ELLIPSE|8 A|10 5|20 3|11 40|21 0|40 0.5|41 0|42 6.283185307"]).0);
    ed.execute(Command::SetHeight { mm: 12.0 }).unwrap();
    let mesh = extrude::extrude_document(ed.doc(), None).unwrap();
    let exact = PI * 40.0 * 20.0 * 12.0;
    assert!(mesh.is_watertight() && (mesh.volume() - exact).abs() < exact * 2e-3, "{}", mesh.volume());
}

#[test]
fn partial_ellipse_stays_open() {
    let g = only(&[], "0 ELLIPSE|8 A|10 0|20 0|11 0|21 10|40 0.5|41 0|42 1.5707963267948966");
    let (points, closed) = vertices(&g);
    assert!(!closed);
    // 장축이 +Y이면 단축은 −X다.
    assert!(points[0].distance(v(0.0, 10.0)) < 1e-9 && points[points.len() - 1].distance(v(-5.0, 0.0)) < 1e-9);
    let (doc, warnings) = read(&[], &["0 ELLIPSE|8 A|10 0|20 0|11 0|21 0|40 0.5|41 0|42 6.283185307"]);
    assert_eq!((doc.entities().len(), warnings.len()), (0, 1), "크기가 없는 타원은 경고한다");
}

// ── SPLINE ────────────────────────────────────────────────

#[test]
fn spline_follows_bezier_and_keeps_ends() {
    // 양 끝 매듭이 4번 겹친 3차 스플라인은 베지어 곡선이다.
    let entity = "0 SPLINE|8 A|70 8|71 3|72 8|73 4|40 0|40 0|40 0|40 0|40 1|40 1|40 1|40 1\
                  |10 0|20 0|30 0|10 0|20 40|30 0|10 60|20 40|30 0|10 60|20 0|30 0";
    let g = only(&[], entity);
    let (points, closed) = vertices(&g);
    assert!(!closed && points[0] == v(0.0, 0.0) && points[points.len() - 1].distance(v(60.0, 0.0)) < 1e-9);
    let bezier: Vec<Vec2> = (0..=4000)
        .map(|i| {
            let t = f64::from(i) / 4000.0;
            let s = 1.0 - t;
            v(0.0, 40.0) * (3.0 * s * s * t) + v(60.0, 40.0) * (3.0 * s * t * t) + v(60.0, 0.0) * (t * t * t)
        })
        .collect();
    let near = |p: Vec2| bezier.iter().map(|q| q.distance(p)).fold(f64::INFINITY, f64::min);
    assert!(deviation(&g, near) <= DEVIATION);
}

#[test]
fn invalid_spline_falls_back_to_control_points() {
    let bad_knots = "0 SPLINE|8 A|71 3|40 0|40 1|10 0|20 0|30 0|10 10|20 5|30 0|10 20|20 0|30 0";
    let (doc, warnings) = read(&[], &[bad_knots]);
    assert_eq!(vertices(&shapes(&doc)[0]), (vec![v(0.0, 0.0), v(10.0, 5.0), v(20.0, 0.0)], false));
    assert!(warnings.len() == 1 && warnings[0].contains("SPLINE") && warnings[0].contains("제어점"), "{warnings:?}");
    let (doc, warnings) = read(&[], &["0 SPLINE|8 A|71 3|10 1|20 1|30 0", "0 LINE|8 A|10 0|20 0|11 1|21 0"]);
    assert_eq!(doc.entities().len(), 1);
    assert!(warnings.len() == 1 && warnings[0].contains("유효한 점이 부족"), "{warnings:?}");
}

// ── HATCH ─────────────────────────────────────────────────

const HATCH: &str = "0 HATCH|8 해치|10 0|20 0|30 0|210 0|220 0|230 1|2 ANSI31|70 0|71 0";
const TAIL: &str = "75 0|76 1|52 45|41 1|77 0|78 1|53 45|43 0|44 0|45 -2|46 2|79 0|98 1|10 5|20 5";

#[test]
fn hatch_keeps_outer_and_hole() {
    // 외곽은 순서가 섞인 방향의 선과 호, 홀은 bulge가 있는 폴리선이다.
    let entity = format!(
        "{HATCH}|91 2|92 1|93 4|72 1|10 0|20 0|11 40|21 0|72 2|10 40|20 10|40 10|50 270|51 90|73 1\
         |72 1|10 0|20 20|11 40|21 20|72 1|10 0|20 20|11 0|21 0|97 0\
         |92 2|72 1|73 1|93 2|10 10|20 10|42 1|10 14|20 10|42 1|97 1|330 1F|{TAIL}"
    );
    let (doc, warnings) = read(&[], &["0 LINE|8 A|10 0|20 0|11 1|21 0", &entity, "0 LINE|8 A|10 0|20 0|11 0|21 1"]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let e: Vec<_> = doc.entities().collect();
    assert_eq!(e.len(), 4, "파일의 순서를 지킨다");
    let area = |i: usize| geom::path_area(&e[i].geometry.segments()).abs();
    for i in [1, 2] {
        assert!(vertices(&e[i].geometry).1);
        assert_eq!(doc.layer(e[i].layer).unwrap().name, "해치");
    }
    assert!((area(1) - (800.0 + PI * 50.0)).abs() < 1e-9, "{}", area(1));
    assert!((area(2) - PI * 4.0).abs() < 1e-9);
}

#[test]
fn hatch_curved_edges_and_blocks() {
    // 시계 방향 호는 각도의 부호가 뒤집혀 저장된다: 여기서는 (0,10)에서 (10,0)으로 간다.
    let quarter = format!(
        "{HATCH}|91 1|92 1|93 3|72 1|10 0|20 0|11 0|21 10|72 2|10 0|20 0|40 10|50 270|51 360|73 0\
         |72 1|10 10|20 0|11 0|21 0|97 0|{TAIL}"
    );
    let g = only(&[("2 H", &quarter)], "0 INSERT|8 A|2 H|10 100|20 0|41 2|42 2");
    assert!((geom::path_area(&g.segments()).abs() - PI * 100.0).abs() < 1e-9, "{g:?}");
    let ellipse = format!("{HATCH}|91 1|92 1|93 1|72 3|10 0|20 0|11 20|21 0|40 0.5|50 0|51 360|73 1|97 0|{TAIL}");
    let g = only(&[], &ellipse);
    assert!(vertices(&g).1 && (geom::path_area(&g.segments()) - PI * 200.0).abs() < 1.0);
    let spline = format!(
        "{HATCH}|91 1|92 1|93 2|72 4|94 2|73 0|74 0|95 6|96 3|40 0|40 0|40 0|40 1|40 1|40 1\
         |10 0|20 0|10 10|20 20|10 20|20 0|97 0|72 1|10 20|20 0|11 0|21 0|97 0|{TAIL}"
    );
    let g = only(&[], &spline);
    // 포물선 아래 넓이는 2/3 × 밑변 × 높이다.
    assert!(vertices(&g).1 && (geom::path_area(&g.segments()).abs() - 2.0 / 3.0 * 200.0).abs() < 0.2);
}

#[test]
fn broken_hatch_is_reported() {
    let gap = format!("{HATCH}|91 1|92 1|93 2|72 1|10 0|20 0|11 10|21 0|72 1|10 50|20 0|11 50|21 9|97 0|{TAIL}");
    let (doc, warnings) = read(&[], &[&gap]);
    assert_eq!(shapes(&doc).iter().map(|g| vertices(g).1).collect::<Vec<_>>(), [false, false]);
    assert!(warnings.len() == 1 && warnings[0].contains("HATCH"), "{warnings:?}");
    for bad in
        [HATCH.to_string(), format!("{HATCH}|91 3|92 2|72 0|73 1|93 99999999|10 0|20 0"), format!("{HATCH}|91 x")]
    {
        let (doc, warnings) = read(&[], &[&bad, "0 LINE|8 A|10 0|20 0|11 1|21 0"]);
        assert_eq!((doc.entities().len(), warnings.len()), (1, 1), "{bad} {warnings:?}");
    }
}

/// 해치 경계가 기존 윤곽과 겹쳐도 도면 전체의 돌출을 막지 않는다.
#[test]
fn hatch_does_not_break_extrusion() {
    let square = "0 LWPOLYLINE|8 A|90 4|70 1|10 0|20 0|10 10|20 0|10 10|20 10|10 0|20 10";
    let hatch = format!("{HATCH}|91 1|92 3|72 0|73 1|93 4|10 0|20 0|10 10|20 0|10 10|20 10|10 0|20 10|97 0|{TAIL}");
    let (doc, _) = read(&[], &[square, &hatch]);
    assert_eq!(doc.entities().len(), 2);
    assert!((extrude::extrude_document(&doc, None).unwrap().volume() - 1800.0).abs() < 1e-9);
}

/// 구버전 문자열 손질이 일반 문자와 레이어 이름을 바꾸지 않는다.
#[test]
fn legacy_strings_survive() {
    let bytes = file("AC1015", 4, &[], &[r"0 TEXT|8 한글층|10 0|20 0|40 2|1 끝\짧 \U+00D814^ x"]);
    let (doc, _) = dxf_io::import(&bytes, "").unwrap();
    let Geometry::Text { content, .. } = &shapes(&doc)[0] else { panic!() };
    assert_eq!((content.as_str(), doc.layers()[0].name.as_str()), ("끝\\짧 Ø14^x", "한글층"));
}
