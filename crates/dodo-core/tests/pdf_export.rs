//! 벡터 PDF의 파일 구조와 종이 위 결과를 콘텐츠 스트림 수준에서 검사한다.

use dodo_core::document::layers;
use dodo_core::pdf_io::{PdfOptions, PdfOrientation, PdfScope, export_with_options};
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
    let header = std::str::from_utf8(&pdf[start..])
        .unwrap_or_else(|e| std::str::from_utf8(&pdf[start..start + e.valid_up_to()]).unwrap());
    let count: usize = header.strip_prefix("xref\n0 ").expect("xref 헤더").lines().next().unwrap().parse().unwrap();
    assert!(count >= 6, "최소 6개 엔트리: {count}");
    let head_len = format!("xref\n0 {count}\n").len();
    let table = &pdf[start + head_len..start + head_len + count * 20];
    assert_eq!(&table[..20], b"0000000000 65535 f \n");
    for (i, row) in table.chunks(20).enumerate().skip(1) {
        let row = std::str::from_utf8(row).unwrap();
        assert_eq!(&row[10..], " 00000 n \n");
        let offset: usize = row[..10].parse().unwrap();
        assert!(pdf[offset..].starts_with(format!("{i} 0 obj\n").as_bytes()), "객체 {i}의 오프셋");
    }
    assert!(tail.contains(&format!("trailer\n<< /Size {count} /Root 1 0 R >>")));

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
    assert!(
        !before.0.contains(&shown(b"1:1")) && before.1.is_empty(),
        "한글 문자는 경고 없이 벡터 출력: {:?}",
        before.1
    );
    let raw_before = pdf_io::export(ed.doc()).unwrap().0;
    assert!(raw_before.windows(14).any(|w| w == b"/Subtype /Form"), "한글 Form XObject 포함");
    ed.execute(Command::SetLayerVisible { layer: layers::NOTE, visible: false }).unwrap();
    ed.execute(Command::SetLayerLocked { layer: layers::OUTLINE, locked: true }).unwrap();
    let (c, warnings) = export(ed.doc());
    assert!(warnings.is_empty(), "숨긴 문자는 경고하지 않는다");
    assert!(operands(&c, "c").is_empty());
    let raw_after = pdf_io::export(ed.doc()).unwrap().0;
    assert!(!raw_after.windows(14).any(|w| w == b"/Subtype /Form"), "숨긴 한글은 Form XObject에 넣지 않는다");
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
    let mut ed = drawing(layers::NOTE, vec![text("볼트 M8", 5.0, 0.0), text("45m, -3℃", 5.0, 0.0)]);
    draw(&mut ed, layers::NOTE, vec![rect(1000.0, 10.0)]);
    let mut doc = ed.doc().clone();
    doc.name = "도면 A".into();
    let (c, warnings) = export(&doc);
    assert!(warnings.is_empty(), "한글과 ℃는 벡터 글리프로 출력: {warnings:?}");
    let raw = pdf_io::export(&doc).unwrap().0;
    assert!(raw.windows(14).any(|w| w == b"/Subtype /Form"));
    assert!(c.contains("/G0 Do"));
    assert!(!c.contains(&shown(b"?? M8")) && !c.contains(&shown(b"?? A")));

    // 어떤 시스템 글꼴에도 없는 사설 영역(PUA) 문자는 ?로 대체하고 한 번 경고한다.
    let mut pua = drawing(layers::NOTE, vec![text("\u{E000} M8", 5.0, 0.0)]);
    pua.execute(Command::Draw { layer: Some(layers::NOTE), geometry: vec![rect(100.0, 10.0)] }).unwrap();
    let (c_pua, w_pua) = export(pua.doc());
    assert_eq!(w_pua, ["PDF 글꼴에서 찾을 수 없는 문자 1개를 ?로 바꿨습니다"]);
    assert!(c_pua.contains(&shown(b"? M8")));
}

#[test]
fn huge_and_distant_drawings_stay_finite() {
    let ed = drawing(layers::OUTLINE, vec![line(-1e9, -1e9, 1e9, 1e9), text("A", 1.0, 0.0)]);
    let (c, _) = export(ed.doc());
    for p in operands(body(&c), "m").into_iter().chain(operands(body(&c), "l")) {
        assert!(p[0] > 0.0 && p[0] < PORTRAIT.0 && p[1] > 0.0 && p[1] < PORTRAIT.1);
    }
}

// ── 범위·방향·도면틀·색 옵션 ─────────────────────────────────────

const INK: [f64; 3] = [0x17 as f64 / 255.0, 0x23 as f64 / 255.0, 0x33 as f64 / 255.0];

fn region(ax: f64, ay: f64, bx: f64, by: f64) -> Aabb {
    Aabb { min: Vec2::new(ax, ay), max: Vec2::new(bx, by) }
}

fn cropped(r: Aabb) -> PdfOptions {
    PdfOptions { scope: PdfScope::Region(r), ..PdfOptions::default() }
}

fn page_of(pdf: &[u8]) -> (f64, f64) {
    let text = String::from_utf8_lossy(pdf).into_owned();
    let v = text.split("/MediaBox [0 0 ").nth(1).unwrap().split(']').next().unwrap();
    let (w, h) = v.split_once(' ').unwrap();
    (w.parse().unwrap(), h.parse().unwrap())
}

/// 클리핑 사각형(mm)과, 클립 안쪽·바깥쪽 콘텐츠.
fn clip(content: &str) -> ([f64; 4], String, String) {
    let boxes = operands(content, "re W n");
    assert_eq!(boxes.len(), 1, "클립은 하나다");
    let (before, after) = content.split_once("re W n\n").unwrap();
    assert_eq!(before.lines().count(), 2, "본문보다 먼저 q와 사각형이 온다");
    assert!(before.starts_with("q\n"));
    // 짝이 맞는 Q까지가 클립 안쪽이다.
    let (mut depth, mut end) = (1, 0);
    for line in after.split_inclusive('\n') {
        match line {
            "q\n" => depth += 1,
            "Q\n" => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            break;
        }
        end += line.len();
    }
    assert_eq!(depth, 0);
    let b = &boxes[0];
    (std::array::from_fn(|i| b[i] / PT), after[..end].into(), after[end + 2..].into())
}

fn near(a: &[f64], b: &[f64]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3), "{a:?} != {b:?}");
}

#[test]
fn default_options_reproduce_the_original_export() {
    let options = PdfOptions::default();
    assert_eq!(
        options,
        PdfOptions {
            title: None,
            scope: PdfScope::All,
            orientation: PdfOrientation::Auto,
            show_frame: true,
            monochrome: false
        }
    );
    let mut korean = drawing(layers::NOTE, vec![text("볼트 \u{E000}", 5.0, 0.3)]);
    draw(&mut korean, layers::OUTLINE, vec![rect(900.0, 300.0)]);
    for doc in [&sample::bracket(), korean.doc(), &Document::new("")] {
        assert_eq!(export_with_options(doc, &options), pdf_io::export(doc));
        let titled = PdfOptions { title: Some("Rev B".into()), ..PdfOptions::default() };
        assert_eq!(export_with_options(doc, &titled).unwrap().0, pdf_io::export_pdf(doc, "Rev B"));
    }
    // 도면 전체 출력에는 클립이 없다.
    assert!(!export(&sample::bracket()).0.contains(" W n"));
}

#[test]
fn orientation_follows_the_scope_or_the_choice() {
    use PdfOrientation::*;
    let ed = drawing(layers::OUTLINE, vec![rect(200.0, 100.0)]);
    let id = ed.doc().entities().next().unwrap().id;
    let square = region(0.0, 0.0, 50.0, 50.0);
    for (scope, orientation, page) in [
        (PdfScope::All, Auto, LANDSCAPE),
        (PdfScope::All, Portrait, PORTRAIT),
        (PdfScope::Selection(vec![id]), Auto, LANDSCAPE),
        (PdfScope::Selection(vec![id]), Portrait, PORTRAIT),
        (PdfScope::Region(region(0.0, 0.0, 120.0, 80.0)), Auto, LANDSCAPE),
        (PdfScope::Region(region(0.0, 0.0, 80.0, 120.0)), Auto, PORTRAIT),
        (PdfScope::Region(square), Auto, PORTRAIT),
        (PdfScope::Region(square), Landscape, LANDSCAPE),
        (PdfScope::Region(region(0.0, 0.0, 120.0, 80.0)), Portrait, PORTRAIT),
    ] {
        for show_frame in [true, false] {
            let options = PdfOptions { scope: scope.clone(), orientation, show_frame, ..PdfOptions::default() };
            let (pdf, _) = export_with_options(ed.doc(), &options).unwrap();
            content(&pdf);
            assert_eq!(page_of(&pdf), page, "{options:?}");
        }
    }
}

#[test]
fn frameless_output_has_no_title_block_and_uses_the_wider_area() {
    let mut doc = drawing(layers::OUTLINE, vec![rect(1000.0, 100.0)]).doc().clone();
    doc.name = "도면".into();
    let options = PdfOptions { show_frame: false, ..PdfOptions::default() };
    let (pdf, warnings) = export_with_options(&doc, &options).unwrap();
    let c = content(&pdf);
    assert!(warnings.is_empty() && !c.contains("Tj") && !c.contains(" Do"));
    assert!(!pdf.windows(14).any(|w| w == b"/Subtype /Form"), "쓰지 않는 표제란 글리프는 준비하지 않는다");
    // 선폭 0.25mm를 포함해 10mm 여백 안쪽의 폭 277mm를 채운다.
    let x: Vec<f64> = operands(&c, "m").iter().chain(&operands(&c, "l")).map(|p| p[0] / PT).collect();
    let (lo, hi) = (x.iter().copied().fold(f64::MAX, f64::min), x.iter().copied().fold(f64::MIN, f64::max));
    assert!((lo - 10.125).abs() < 0.05 && (hi - 286.875).abs() < 0.05, "{lo} {hi}");
}

/// 120×80mm 영역을 가로·무틀로 내보내면 277mm 폭을 채우고 위아래에 같은 여백이 남는다.
#[test]
fn region_fills_the_width_at_an_exact_scale() {
    let r = region(-60.0, -40.0, 60.0, 40.0);
    let ed = drawing(layers::OUTLINE, vec![line(-60.0, -40.0, 60.0, 40.0), line(-500.0, 0.0, 500.0, 0.0)]);
    let options = PdfOptions { show_frame: false, orientation: PdfOrientation::Landscape, ..cropped(r) };
    let c = content(&export_with_options(ed.doc(), &options).unwrap().0);
    let (b, inside, outside) = clip(&c);
    let height = 80.0 * 277.0 / 120.0;
    near(&b, &[10.0, 105.0 - height / 2.0, 277.0, height]);
    assert!(outside.is_empty());
    let mm = |p: &[f64]| [p[0] / PT, p[1] / PT];
    let (starts, ends) = (operands(&inside, "m"), operands(&inside, "l"));
    near(&mm(&starts[0]), &[10.0, 105.0 - height / 2.0]);
    near(&mm(&ends[0]), &[287.0, 105.0 + height / 2.0]);
    // 경계를 넘는 선은 원래 길이대로 쓰고 클립이 자른다.
    near(&mm(&starts[1]), &[148.5 - 500.0 * 277.0 / 120.0, 105.0]);
}

#[test]
fn region_clip_covers_the_body_but_not_the_frame() {
    let doc = sample::bracket();
    // 폭 130.5mm는 261mm로 확대되고 폭 2610mm는 1:10으로 줄어든다.
    for (r, label) in [(region(-65.25, -10.0, 65.25, 10.0), "2:1"), (region(-1305.0, -50.0, 1305.0, 50.0), "1:10")] {
        let c = content(&export_with_options(&doc, &cropped(r)).unwrap().0);
        let (b, inside, outside) = clip(&c);
        let height = r.size().y * 261.0 / r.size().x;
        near(&b, &[18.0, 117.0 - height / 2.0, 261.0, height]);
        assert!(!inside.is_empty() && !inside.contains(&shown(b"dodoCAD")));
        for s in [label, "dodoCAD", "Bracket_01"] {
            assert!(outside.contains(&shown(s.as_bytes())), "{s}");
        }
        assert_eq!(outside.lines().filter(|l| *l == "q").count(), 1, "클립 밖에는 도면틀뿐이다");
    }
}

#[test]
fn region_collects_touching_visible_entities_only() {
    let mut ed = drawing(
        layers::OUTLINE,
        vec![line(-5.0, 5.0, 5.0, 5.0), line(10.0, 0.0, 20.0, 0.0), line(10.1, 0.0, 20.0, 0.0)],
    );
    draw(&mut ed, layers::NOTE, vec![line(1.0, 1.0, 2.0, 2.0)]);
    ed.execute(Command::SetLayerVisible { layer: layers::NOTE, visible: false }).unwrap();
    let r = region(0.0, 0.0, 10.0, 10.0);
    let c = content(&export_with_options(ed.doc(), &cropped(r)).unwrap().0);
    assert!(c.contains(&shown(b"Entities 2")), "걸친 선과 닿은 선만 담는다");
    // 유효한 빈 공간은 그대로 빈 도면으로 나온다.
    let empty = content(&export_with_options(ed.doc(), &cropped(region(500.0, 500.0, 600.0, 550.0))).unwrap().0);
    assert!(clip(&empty).1.is_empty() && empty.contains(&shown(b"Entities 0")));
}

#[test]
fn invalid_regions_never_fall_back_to_the_whole_drawing() {
    let doc = sample::bracket();
    for r in [
        region(0.0, 0.0, 0.0, 10.0),
        region(0.0, 0.0, 10.0, 1e-6),
        region(10.0, 0.0, 0.0, 10.0),
        region(0.0, 10.0, 10.0, 0.0),
        region(f64::NAN, 0.0, 10.0, 10.0),
        region(0.0, 0.0, f64::INFINITY, 10.0),
        region(-f64::MAX, 0.0, f64::MAX, 10.0),
        Aabb::EMPTY,
    ] {
        assert!(matches!(export_with_options(&doc, &cropped(r)), Err(CadError::InvalidGeometry(_))), "{r:?}");
    }
    // 한계 바로 위와 극단적인 비율은 양의 클립으로 나온다.
    for r in [region(0.0, 0.0, 1.1e-6, 1.1e-6), region(-1e8, 0.0, 1e8, 1e-3)] {
        let b = operands(&content(&export_with_options(&doc, &cropped(r)).unwrap().0), "re W n");
        assert!(b[0][2] > 0.0 && b[0][3] > 0.0, "{b:?}");
    }
}

#[test]
fn selection_keeps_document_order_and_skips_hidden_objects() {
    let mut ed = drawing(layers::OUTLINE, vec![line(0.0, 0.0, 30.0, 0.0), line(0.0, 0.0, 10.0, 20.0)]);
    draw(&mut ed, layers::HOLES, vec![Geometry::Circle { center: Vec2::ZERO, radius: 5.0 }]);
    draw(&mut ed, layers::NOTE, vec![line(0.0, 0.0, 999.0, 0.0)]);
    ed.execute(Command::SetLayerVisible { layer: layers::NOTE, visible: false }).unwrap();
    let ids: Vec<EntityId> = ed.doc().entities().map(|e| e.id).collect();
    let selected = |ids: Vec<EntityId>| {
        export_with_options(ed.doc(), &PdfOptions { scope: PdfScope::Selection(ids), ..PdfOptions::default() })
    };
    let picked = selected(vec![ids[2], ids[0], ids[2], ids[3], 9999]).unwrap();
    assert_eq!(picked, selected(vec![ids[0], ids[2]]).unwrap());
    let c = content(&picked.0);
    assert!(c.contains(&shown(b"Entities 2")) && !c.contains(" W n"));
    assert_eq!((operands(body(&c), "l").len(), operands(body(&c), "c").len()), (1, 4));
    for none in [vec![], vec![ids[3]], vec![9999]] {
        assert!(matches!(selected(none), Err(CadError::NotFound(_))));
    }
}

#[test]
fn monochrome_uses_one_ink_and_keeps_dashes() {
    let mut ed = Editor::new(Document::new("Test"));
    for layer in 1..=8 {
        draw(&mut ed, layer, vec![line(0.0, layer as f64, 50.0, layer as f64), text("가", 5.0, 0.0)]);
    }
    let options = PdfOptions { monochrome: true, ..PdfOptions::default() };
    let c = content(&export_with_options(ed.doc(), &options).unwrap().0);
    for op in ["RG", "rg"] {
        let colors = operands(&c, op);
        assert_eq!(colors.len(), 17, "객체 16개와 도면틀");
        for color in colors {
            assert!(color.iter().zip(INK).all(|(a, b)| (a - b).abs() < 1e-4));
        }
    }
    let color = export(ed.doc()).0;
    for dash in ["[6 3 1.5 3] 0 d", "[4 3] 0 d"] {
        assert_eq!(c.matches(dash).count(), color.matches(dash).count());
    }
    assert_eq!(operands(&c, "w"), operands(&color, "w"), "선폭은 그대로다");
}

/// 한글 외곽선(Form XObject)도 클립 안에서 그려지고 경고가 없다.
#[test]
fn korean_glyphs_are_drawn_inside_the_clip() {
    let mut ed = drawing(layers::NOTE, vec![text("볼트 체결부", 5.0, 0.0)]);
    let length = DimensionKind::Linear { a: Vec2::ZERO, b: Vec2::new(300.0, 0.0), offset: 10.0 };
    draw(&mut ed, layers::DIMENSION, vec![dimension(length, None)]);
    for monochrome in [false, true] {
        for show_frame in [false, true] {
            let options = PdfOptions { monochrome, show_frame, ..cropped(region(0.0, 0.0, 20.0, 12.0)) };
            let (pdf, warnings) = export_with_options(ed.doc(), &options).unwrap();
            assert!(warnings.is_empty(), "{warnings:?}");
            assert!(pdf.windows(14).any(|w| w == b"/Subtype /Form"));
            let (_, inside, outside) = clip(&content(&pdf));
            assert_eq!(inside.matches(" Do\n").count(), 5);
            assert!(!outside.contains(" Do\n") && outside.is_empty() != show_frame);
        }
    }
}
