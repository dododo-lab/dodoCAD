//! 치수를 알고 있는 DWG 표본을 만든다. 앱의 DWG 가져오기를 확인하는 용도이며 제품 기능이 아니다.
//!
//! `cargo run -p dodo-core --example export_dwg_sample -- 출력.dwg`

use acadrust::entities::{Arc, Circle, EntityCommon, Insert, Line, LwPolyline, Spline, Text};
use acadrust::tables::{BlockRecord, Layer, LineType, LineTypeElement};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{CadDocument, Color, DwgWriter, DxfError, EntityType, TableEntry};

pub const OUTLINE: &str = "외곽선";
pub const CENTER: &str = "중심선";

pub fn point(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

pub fn on(layer: &str) -> EntityCommon {
    EntityCommon { layer: layer.into(), ..Default::default() }
}

/// mm 단위의 빈 도면. 유니코드 이전 버전도 한글을 담도록 코드 페이지를 정한다.
pub fn drawing(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    doc.header.insertion_units = 4;
    doc.header.code_page = "ANSI_949".into();
    doc
}

pub fn add_layer(doc: &mut CadDocument, name: &str, color: Color, line_type: &str) -> Result<(), DxfError> {
    let mut layer = Layer::with_color(name, color);
    layer.line_type = line_type.into();
    doc.layers.add(layer)
}

/// 블록을 정의하고 `entities`를 그 안에 넣는다.
pub fn add_block(
    doc: &mut CadDocument,
    name: &str,
    base: Vector3,
    entities: impl IntoIterator<Item = EntityType>,
) -> Result<(), DxfError> {
    let mut block = BlockRecord::new(name);
    let handle = doc.allocate_handle();
    block.set_handle(handle);
    block.block_entity_handle = doc.allocate_handle();
    block.block_end_handle = doc.allocate_handle();
    block.base_point = base;
    doc.block_records.add(block)?;
    for mut e in entities {
        e.common_mut().owner_handle = handle;
        doc.add_entity(e)?;
    }
    Ok(())
}

/// 100×60 외곽, Ø20 원, 반지름 15 사분원, 스플라인, 한글 문자, 두 번 놓은 `구멍` 블록.
pub fn sample(version: DxfVersion) -> Result<CadDocument, DxfError> {
    let mut doc = drawing(version);
    let mut center = LineType::new("CENTER");
    for e in [12.0, -4.0, 2.0, -4.0] {
        center.add_element(if e > 0.0 { LineTypeElement::dash(e) } else { LineTypeElement::space(-e) });
    }
    doc.line_types.add(center)?;
    add_layer(&mut doc, OUTLINE, Color::Rgb { r: 18, g: 52, b: 86 }, "Continuous")?;
    add_layer(&mut doc, CENTER, Color::Index(1), "CENTER")?;

    let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 60.0), (0.0, 60.0)];
    let mut outline = LwPolyline::from_points(corners.map(|(x, y)| Vector2::new(x, y)).to_vec());
    outline.close();
    outline.common = on(OUTLINE);
    let mut circle = Circle::from_coords(50.0, 30.0, 0.0, 10.0);
    circle.common = on(OUTLINE);
    let mut arc = Arc::from_center_radius_angles(point(85.0, 45.0), 15.0, 0.0, std::f64::consts::FRAC_PI_2);
    arc.common = on(OUTLINE);
    let mut axis = Line::from_coords(-10.0, 30.0, 0.0, 110.0, 30.0, 0.0);
    axis.common = on(CENTER);
    let mut spline =
        Spline::from_control_points(3, vec![point(10.0, 10.0), point(30.0, 25.0), point(60.0, 0.0), point(90.0, 10.0)]);
    spline.common = on(OUTLINE);
    let mut text = Text::with_value("도면 표본", point(5.0, 65.0)).with_height(5.0);
    text.common = on(OUTLINE);
    for e in [
        EntityType::LwPolyline(outline),
        EntityType::Circle(circle),
        EntityType::Arc(arc),
        EntityType::Line(axis),
        EntityType::Spline(spline),
        EntityType::Text(text),
    ] {
        doc.add_entity(e)?;
    }
    add_block(&mut doc, "구멍", point(1.0, 1.0), [EntityType::Circle(Circle::from_coords(1.0, 1.0, 0.0, 3.0))])?;
    for x in [10.0, 90.0] {
        let mut insert = Insert::new("구멍", point(x, 50.0));
        insert.common = on(OUTLINE);
        doc.add_entity(EntityType::Insert(insert))?;
    }
    Ok(doc)
}

#[allow(dead_code)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("사용법: export_dwg_sample <출력.dwg>")?;
    std::fs::write(&path, DwgWriter::write_to_vec(&sample(DxfVersion::AC1032)?)?)?;
    println!("완료: {}", std::path::Path::new(&path).display());
    Ok(())
}
