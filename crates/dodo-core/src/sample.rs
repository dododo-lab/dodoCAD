//! 표준 샘플 `Bracket_01`.

use crate::document::layers;
use crate::{DimensionKind, Document, Geometry, PolyVertex, Vec2};

pub const HOLES: [(f64, f64); 4] = [(-60.0, -25.0), (60.0, -25.0), (60.0, 25.0), (-60.0, 25.0)];

/// 160×90mm 브래킷. 모따기 12×12, 관통 4×Ø14, 중앙 슬롯 70×22, 높이 18mm.
pub fn bracket() -> Document {
    let mut doc = Document::new("Bracket_01");
    let outline = [
        (-68.0, -45.0),
        (68.0, -45.0),
        (80.0, -33.0),
        (80.0, 33.0),
        (68.0, 45.0),
        (-68.0, 45.0),
        (-80.0, 33.0),
        (-80.0, -33.0),
    ];
    let closed = |vertices| Geometry::Polyline { vertices, closed: true };
    doc.add_unlogged(
        layers::OUTLINE,
        closed(outline.iter().map(|&(x, y)| PolyVertex::new(x, y, 0.0)).collect()),
        false,
    );
    doc.add_unlogged(
        layers::OUTLINE,
        closed(vec![
            PolyVertex::new(-24.0, -11.0, 0.0),
            PolyVertex::new(24.0, -11.0, 1.0),
            PolyVertex::new(24.0, 11.0, 0.0),
            PolyVertex::new(-24.0, 11.0, 1.0),
        ]),
        false,
    );
    for (x, y) in HOLES {
        let center = Vec2::new(x, y);
        doc.add_unlogged(layers::HOLES, Geometry::Circle { center, radius: 7.0 }, false);
        // Ø22는 자리파기 표시용 동심원으로 절삭하지 않는다.
        doc.add_unlogged(layers::HOLES, Geometry::Circle { center, radius: 11.0 }, true);
    }
    let mut center_line = |ax, ay, bx, by| {
        doc.add_unlogged(layers::CENTER, Geometry::Line { a: Vec2::new(ax, ay), b: Vec2::new(bx, by) }, true);
    };
    center_line(-90.0, 0.0, 90.0, 0.0);
    center_line(0.0, -52.0, 0.0, 52.0);
    for (x, y) in HOLES {
        center_line(x - 15.0, y, x + 15.0, y);
        center_line(x, y - 15.0, x, y + 15.0);
    }
    let linear = |ax, ay, bx, by, offset| DimensionKind::Linear { a: Vec2::new(ax, ay), b: Vec2::new(bx, by), offset };
    for (dimension, text) in [
        (linear(-80.0, 33.0, 80.0, 33.0, 28.0), None),
        (linear(-68.0, -45.0, -68.0, 45.0, 28.0), None),
        (linear(-60.0, -25.0, 60.0, -25.0, -34.0), None),
        (DimensionKind::Leader { tip: Vec2::new(60.0, 32.0), elbow: Vec2::new(67.0, 50.0) }, Some("4×Ø14".to_string())),
    ] {
        doc.add_unlogged(layers::DIMENSION, Geometry::Dimension { dimension, text }, true);
    }
    doc.camera = doc.fit_camera(Vec2::new(1600.0, 1000.0), 80.0);
    doc
}

/// 단면적의 해석해(mm²).
pub fn bracket_area() -> f64 {
    160.0 * 90.0 - 4.0 * 72.0 - 48.0 * 22.0 - std::f64::consts::PI * (121.0 + 4.0 * 49.0)
}
