//! 벡터 PDF의 파일 구조와 종이 위 결과를 콘텐츠 스트림 수준에서 검사한다.

use dodo_core::document::layers;
use dodo_core::*;
use std::f64::consts::{FRAC_PI_2, PI};

const PT: f64 = 72.0 / 25.4;

/// 파일 구조를 검증하고 콘텐츠 스트림을 돌려준다.
fn content(pdf: &[u8]) -> String {
    assert!(pdf.starts_with(b"%PDF-1.4\n%") && pdf[10..14].iter().all(|b| *b >= 0x80));
    assert!(pdf.ends_with(b"%%EOF\n"));
    let find = |from: usize, needle: &[u8]| {
        from + pdf[from..].windows(needle.len()).position(|w| w == needle).expect("찾을 수 없는 항목")
    };
    let tail = std::str::from_utf8(&pdf[find(0, b"\nxref\n") + 1..]).unwrap();
    let start: usize = tail.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    assert!(pdf[start..].starts_with(b"xref\n0 6\n"));
    let table = &pdf[start + 9..start + 9 + 6 * 20];
    assert_eq!(&table[..20], b"0000000000 65535 f \n");
    for (i, row) in table.chunks(20).enumerate().skip(1) {
        let row = std::str::from_utf8(row).unwrap();
        assert_eq!(&row[10..], " 00000 n \n");
        let offset: usize = row[..10].parse().unwrap();
        assert!(pdf[offset..].starts_with(format!("{i} 0 obj\n").as_bytes()), "객체 {i}의 오프셋");
    }
    assert!(tail.contains("trailer\n<< /Size 6 /Root 1 0 R >>"));

    let length = find(0, b"/Length ") + 8;
    let digits = std::str::from_utf8(&pdf[length..])
        .unwrap_or_else(|e| std::str::from_utf8(&pdf[length..length + e.valid_up_to()]).unwrap());
    let length: usize = digits.split(' ').next().unwrap().parse().unwrap();
    let begin = find(0, b"stream\n") + 7;
    assert!(pdf[begin + length..].starts_with(b"\nendstream\nendobj\n"), "스트림 길이");
    let text = String::from_utf8(pdf[begin..begin + length].to_vec()).unwrap();
    assert!(text.is_ascii() && !text.contains("NaN") && !text.contains("inf"));
    let count = |op: &str| text.lines().filter(|l| *l == op).count();
    assert_eq!(count("q"), count("Q"));
    text
}

fn export(doc: &Document) -> (String, Vec<String>) {
    let (pdf, warnings) = pdf_io::export(doc).unwrap();
    (content(&pdf), warnings)
}

fn draw(ed: &mut Editor, layer: LayerId, geometry: Vec<Geometry>) {
    ed.execute(Command::Draw { layer: Some(layer), geometry }).unwrap();
}

fn drawing(layer: LayerId, geometry: Vec<Geometry>) -> Editor {
    let mut ed = Editor::new(Document::new("Test"));
    draw(&mut ed, layer, geometry);
    ed
}

fn line(ax: f64, ay: f64, bx: f64, by: f64) -> Geometry {
    Geometry::Line { a: Vec2::new(ax, ay), b: Vec2::new(bx, by) }
}

fn rect(width: f64, height: f64) -> Geometry {
    Geometry::Rectangle { center: Vec2::new(1234.0, -987.0), width, height, rotation: 0.0 }
}

fn dimension(dimension: DimensionKind, text: Option<&str>) -> Geometry {
    Geometry::Dimension { dimension, text: text.map(Into::into) }
}

fn text(content: &str, height: f64, rotation: f64) -> Geometry {
    Geometry::Text { position: Vec2::new(3.0, 4.0), height, rotation, content: content.into() }
}

/// `Tj`에 쓰는 16진수 문자열.
fn shown(bytes: &[u8]) -> String {
    format!("<{}> Tj", bytes.iter().map(|b| format!("{b:02X}")).collect::<String>())
}

/// 연산자로 끝나는 줄의 숫자들.
fn operands(content: &str, op: &str) -> Vec<Vec<f64>> {
    content
        .lines()
        .filter_map(|l| l.strip_suffix(op)?.strip_suffix(' '))
        .map(|l| l.split(' ').map(|n| n.parse().unwrap()).collect())
        .collect()
}

/// 표제란과 도면틀을 뺀 도형 부분.
fn body(content: &str) -> &str {
    let frame = content.rfind("\nq\n").map_or(0, |i| i + 1);
    &content[..frame]
}

fn media_box(doc: &Document) -> (f64, f64) {
    let pdf = pdf_io::export(doc).unwrap().0;
    let text = String::from_utf8_lossy(&pdf).into_owned();
    let v = text.split("/MediaBox [0 0 ").nth(1).unwrap().split(']').next().unwrap();
    let (w, h) = v.split_once(' ').unwrap();
    (w.parse().unwrap(), h.parse().unwrap())
}

const LANDSCAPE: (f64, f64) = (841.89, 595.276);
const PORTRAIT: (f64, f64) = (595.276, 841.89);

#[test]
fn bracket_is_a_complete_vector_drawing() {
    let doc = sample::bracket();
    let (c, warnings) = export(&doc);
    assert!(warnings.is_empty());
    assert_eq!(media_box(&doc), LANDSCAPE);
    for s in ["Bracket_01", "dodoCAD", "1:1", "mm", "Layers 8", "Entities 24", "160.00", "90.00", "120.00"] {
        assert!(c.contains(&shown(s.as_bytes())), "{s}");
    }
    assert!(c.contains(&shown(b"4\xD7\xD814")));
    // 원 8개는 각각 4분원 4개, 슬롯의 반원 2개는 2개씩이다.
    assert_eq!(operands(&c, "c").len(), 8 * 4 + 2 * 2);
    // 선형 치수 3개의 양 끝과 지시선 하나.
    assert_eq!(c.lines().filter(|l| *l == "h f").count(), 7);
    let raw = pdf_io::export(&doc).unwrap().0;
    assert!(!raw.windows(6).any(|w| w == b"/Image"));
    // 이름만 바꾸는 간편 함수도 같은 파일을 만든다.
    assert_eq!(pdf_io::export_pdf(&doc, "Bracket_01"), raw);
    assert!(content(&pdf_io::export_pdf(&doc, "Rev B")).contains(&shown(b"Rev B")));
}

#[test]
fn page_orientation_and_scale() {
    for (w, h, page, scale) in [
        (200.0, 100.0, LANDSCAPE, "1:1"),
        (100.0, 200.0, PORTRAIT, "1:1"),
        (100.0, 100.0, PORTRAIT, "1:1"),
        // 폭 261mm에서 선폭 0.25mm를 뺀 자리에 들어간다: 1000 / 260.75.
        (1000.0, 100.0, LANDSCAPE, "1:3.836"),
        (100.0, 2367.5, PORTRAIT, "1:10"),
    ] {
        let ed = drawing(layers::OUTLINE, vec![rect(w, h)]);
        assert_eq!(media_box(ed.doc()), page, "{w}×{h}");
        let (c, _) = export(ed.doc());
        assert!(c.contains(&shown(scale.as_bytes())), "{w}×{h} → {scale}");
        // 표제란의 축척이 실제 변환과 같고 작도 영역 가운데에 놓인다.
        let points: Vec<_> = operands(body(&c), "m").into_iter().chain(operands(body(&c), "l")).collect();
        let range = |i: usize| {
            let v = points.iter().map(|p| p[i] / PT);
            (v.clone().fold(f64::INFINITY, f64::min), v.fold(f64::NEG_INFINITY, f64::max))
        };
        let ((x0, x1), (y0, y1)) = (range(0), range(1));
        let ratio: f64 = scale[2..].parse().unwrap();
        assert!((x1 - x0 - w / ratio).abs() < 1e-3 && (y1 - y0 - h / ratio).abs() < 1e-3);
        assert!(((x0 + x1) / 2.0 - page.0 / PT / 2.0).abs() < 1e-3);
        assert!(((y0 + y1) / 2.0 - (page.1 / PT / 2.0 + 12.0)).abs() < 1e-3);
    }
}

#[test]
fn straight_lines_have_no_thickness_to_fit() {
    for (g, page) in [(line(5.0, 0.0, 5.0, 900.0), PORTRAIT), (line(0.0, 5.0, 900.0, 5.0), LANDSCAPE)] {
        let ed = drawing(layers::OUTLINE, vec![g]);
        assert_eq!(media_box(ed.doc()), page);
        assert_eq!(operands(body(&export(ed.doc()).0), "l").len(), 1);
    }
    // 점에 가까운 아주 짧은 선도 확대하지 않는다.
    let ed = drawing(layers::OUTLINE, vec![line(0.0, 0.0, 1e-3, 0.0)]);
    assert!(export(ed.doc()).0.contains(&shown(b"1:1")));
}

#[test]
fn empty_and_fully_hidden_documents_print_the_frame() {
    let empty = Document::new("");
    let mut hidden = Editor::new(sample::bracket());
    for layer in 1..=8 {
        hidden.execute(Command::SetLayerVisible { layer, visible: false }).unwrap();
    }
    for (doc, name, count) in [(&empty, "Untitled", "Layers 8"), (hidden.doc(), "Bracket_01", "Layers 0")] {
        assert_eq!(media_box(doc), PORTRAIT);
        let (c, warnings) = export(doc);
        assert!(warnings.is_empty() && body(&c).is_empty());
        for s in [name, count, "Entities 0", "1:1", "mm", "dodoCAD"] {
            assert!(c.contains(&shown(s.as_bytes())), "{s}");
        }
    }
}

#[test]
fn only_visible_layers_count_and_locked_layers_print() {
    let mut ed = drawing(layers::OUTLINE, vec![rect(50.0, 40.0)]);
    let far = Geometry::Circle { center: Vec2::splat(1e6), radius: 5.0 };
    draw(&mut ed, layers::NOTE, vec![far, text("숨김", 5.0, 0.0)]);
    let before = export(ed.doc());
    assert!(!before.0.contains(&shown(b"1:1")) && before.1.len() == 1);
    ed.execute(Command::SetLayerVisible { layer: layers::NOTE, visible: false }).unwrap();
    ed.execute(Command::SetLayerLocked { layer: layers::OUTLINE, locked: true }).unwrap();
    let (c, warnings) = export(ed.doc());
    assert!(warnings.is_empty(), "숨긴 문자는 경고하지 않는다");
    assert!(operands(&c, "c").is_empty());
    for s in ["1:1", "Layers 7", "Entities 1"] {
        assert!(c.contains(&shown(s.as_bytes())), "{s}");
    }
}

#[test]
fn colors_widths_and_dashes_follow_the_layer() {
    let mut ed = Editor::new(Document::new("Test"));
    for layer in 1..=8 {
        draw(&mut ed, layer, vec![line(0.0, layer as f64, 50.0, layer as f64)]);
    }
    let (c, _) = export(ed.doc());
    let inks = [0x172333, 0x14547A, 0x834608, 0x006355, 0x495563, 0x563889, 0x802755, 0x654D00u32];
    let entities: Vec<_> = body(&c).split("Q\n").filter(|s| !s.is_empty()).collect();
    assert_eq!(entities.len(), 8);
    for (i, (e, ink)) in entities.iter().zip(inks).enumerate() {
        let stroke = &operands(e, "RG")[0];
        assert_eq!(stroke, &operands(e, "rg")[0]);
        for (v, shift) in stroke.iter().zip([16, 8, 0]) {
            assert!((v * 255.0 - f64::from(ink >> shift & 0xFF)).abs() < 0.02);
        }
        let width = if i == 0 { 0.25 } else { 0.18 };
        assert!((operands(e, "w")[0][0] - width * PT).abs() < 1e-4);
        let dash = match i {
            2 => "[6 3 1.5 3] 0 d",
            4 => "[4 3] 0 d",
            _ => "[] 0 d",
        };
        assert!(e.lines().any(|l| l == dash), "{dash}");
    }
    // 도면틀은 앞선 대시를 이어받지 않는다.
    assert!(c[body(&c).len()..].contains("[] 0 d"));
}

#[test]
fn curves_are_split_per_quarter_turn() {
    let circle = Geometry::Circle { center: Vec2::ZERO, radius: 10.0 };
    let (c, _) = export(drawing(layers::HOLES, vec![circle]).doc());
    let curves = operands(&c, "c");
    assert_eq!(curves.len(), 4);
    // 90° 제어점 거리는 반지름의 0.55228475배다.
    let start = &operands(body(&c), "m")[0];
    assert!((curves[0][0] - start[0]).abs() < 2e-3);
    assert!((curves[0][1] - start[1] - 5.522_847_5 * PT).abs() < 2e-3);
    assert!(c.contains("h S"));

    let arc = Geometry::Arc { center: Vec2::ZERO, radius: 10.0, start: 0.3, sweep: 1.5 * PI };
    assert_eq!(operands(&export(drawing(layers::HOLES, vec![arc]).doc()).0, "c").len(), 3);
}

#[test]
fn bulges_keep_their_direction() {
    for bulge in [1.0, -1.0] {
        let vertices =
            vec![PolyVertex::new(0.0, 0.0, 0.0), PolyVertex::new(20.0, 0.0, bulge), PolyVertex::new(20.0, 10.0, 0.0)];
        let open = Geometry::Polyline { vertices: vertices.clone(), closed: false };
        let (c, _) = export(drawing(layers::OUTLINE, vec![open]).doc());
        let corner = operands(body(&c), "l")[0].clone();
        let curves = operands(&c, "c");
        assert_eq!(curves.len(), 2);
        // 양수 bulge는 오른쪽(+X)으로, 음수는 왼쪽으로 부푼다.
        assert!((curves[0][4] - corner[0] - 5.0 * bulge * PT).abs() < 2e-3);
        assert!((curves[1][5] - corner[1] - 10.0 * PT).abs() < 2e-3);
        assert!(!body(&c).contains("h S"));

        // 마지막 정점의 bulge는 닫는 변에 쓰인다.
        let mut vertices = vertices;
        vertices[1].bulge = 0.0;
        vertices[2].bulge = bulge * 0.2;
        let closed = Geometry::Polyline { vertices, closed: true };
        let (c, _) = export(drawing(layers::OUTLINE, vec![closed]).doc());
        assert_eq!((operands(&c, "c").len(), operands(body(&c), "l").len()), (1, 2));
        assert!(body(&c).contains("h S"));
    }
}

#[test]
fn every_dimension_kind_has_label_and_arrows() {
    let (o, x) = (Vec2::ZERO, Vec2::new(40.0, 0.0));
    for (kind, label, arrows, lines) in [
        (DimensionKind::Linear { a: o, b: x, offset: 10.0 }, &b"40.00"[..], 2, 3),
        (DimensionKind::Radius { center: o, edge: x }, b"R40.00", 1, 1),
        (DimensionKind::Angular { vertex: o, radius: 30.0, start: 0.0, sweep: FRAC_PI_2 }, b"90.00\xB0", 2, 2),
    ] {
        let (c, warnings) = export(drawing(layers::DIMENSION, vec![dimension(kind.clone(), None)]).doc());
        assert!(warnings.is_empty() && c.contains(&shown(label)), "{kind:?}");
        assert_eq!(c.lines().filter(|l| *l == "h f").count(), arrows);
        // 화살촉의 변 두 개를 뺀 직선.
        assert_eq!(operands(body(&c), "l").len() - 2 * arrows, lines, "{kind:?}");
        assert!(c.contains("BT /F1 9 Tf"));
        let (c, _) = export(drawing(layers::DIMENSION, vec![dimension(kind, Some("TYP"))]).doc());
        assert!(c.contains(&shown(b"TYP")) && !c.contains(&shown(label)), "사용자 문자가 우선이다");
    }
    let leader = |text| dimension(DimensionKind::Leader { tip: o, elbow: Vec2::new(-10.0, 10.0) }, text);
    let (c, _) = export(drawing(layers::DIMENSION, vec![leader(Some("M8"))]).doc());
    let ends = operands(body(&c), "l");
    // 지시선 다음에 꼬리가 왼쪽으로 글자 폭만큼 이어진다: 9pt × (0.833 + 0.556).
    let tail = &ends[ends.len() - 1];
    assert!((ends[0][0] - tail[0] - 9.0 * 1.389).abs() < 2e-3 && ends[0][1] == tail[1]);
    // 문자가 없으면 꼬리도 없다. 남는 직선은 지시선 하나와 화살촉의 변 두 개다.
    let (c, _) = export(drawing(layers::DIMENSION, vec![leader(None)]).doc());
    assert_eq!(operands(body(&c), "l").len(), 3);
}

#[test]
fn short_dimension_arrows_point_inward_from_outside() {
    let arrow = |length: f64| {
        let kind = DimensionKind::Linear { a: Vec2::ZERO, b: Vec2::new(length, 0.0), offset: 5.0 };
        let (c, _) = export(drawing(layers::DIMENSION, vec![dimension(kind, None)]).doc());
        let first = c.split("q\n[] 0 d\n").nth(1).unwrap();
        (operands(first, "m")[0][0], operands(first, "l")[0][0])
    };
    let (tip, back) = arrow(50.0);
    assert!((back - tip - 2.5 * PT).abs() < 2e-3, "왼쪽 화살표는 바깥을 가리킨다");
    let (tip, back) = arrow(3.0);
    assert!((tip - back - 2.5 * PT).abs() < 2e-3, "좁으면 바깥에서 안쪽을 가리킨다");
}

#[test]
fn rotated_multiline_text_and_symbols() {
    let g = text("Ø10 ±0.05\r\n\r45° (2×)\\", 7.18, FRAC_PI_2);
    let (c, warnings) = export(drawing(layers::NOTE, vec![g]).doc());
    assert!(warnings.is_empty());
    let rows: Vec<_> = body(&c).lines().filter(|l| l.starts_with("BT")).collect();
    assert_eq!(rows.len(), 2, "빈 줄은 자리만 차지한다");
    assert!(rows[0].contains(&shown(b"\xD810 \xB10.05")));
    assert!(rows[1].contains(&shown(b"45\xB0 (2\xD7)\\")));
    let matrix = |row: &str| -> Vec<f64> {
        let m = row.split("Tf ").nth(1).unwrap().split(" Tm").next().unwrap();
        m.split(' ').map(|n| n.parse().unwrap()).collect()
    };
    let (a, b) = (matrix(rows[0]), matrix(rows[1]));
    assert_eq!(a[..4], [0.0, 1.0, -1.0, 0.0]);
    // 90° 돌린 글자의 다음 줄은 오른쪽이다. 빈 줄까지 두 줄 간격.
    assert!((b[4] - a[4] - 2.0 * 1.3 * 7.18 * PT).abs() < 2e-3 && (a[5] - b[5]).abs() < 1e-9);
    // 대문자 높이가 지정한 글자 높이와 같다.
    let size: f64 = rows[0].split(' ').nth(2).unwrap().parse().unwrap();
    assert!((size * 0.718 - 7.18 * PT).abs() < 1e-3);
}

#[test]
fn unsupported_characters_warn_once() {
    let mut ed = drawing(layers::NOTE, vec![text("볼트 M8", 5.0, 0.0), text("홀", 5.0, 0.0)]);
    draw(&mut ed, layers::NOTE, vec![rect(1000.0, 10.0)]);
    let mut doc = ed.doc().clone();
    doc.name = "도면 A".into();
    let (c, warnings) = export(&doc);
    assert_eq!(warnings, ["PDF 기본 글꼴에 없는 문자 5개를 ?로 바꿨습니다"]);
    assert!(c.contains(&shown(b"?? M8")) && c.contains(&shown(b"?? A")));
}

#[test]
fn huge_and_distant_drawings_stay_finite() {
    let ed = drawing(layers::OUTLINE, vec![line(-1e9, -1e9, 1e9, 1e9), text("A", 1.0, 0.0)]);
    let (c, _) = export(ed.doc());
    for p in operands(body(&c), "m").into_iter().chain(operands(body(&c), "l")) {
        assert!(p[0] > 0.0 && p[0] < PORTRAIT.0 && p[1] > 0.0 && p[1] < PORTRAIT.1);
    }
}
