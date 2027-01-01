//! HUD의 `selectionSummary`. 속성 인스펙터가 문서를 읽지 않고도 선택을 설명하게 한다.

use super::Session;
use dodo_core::edit::{bounds_of, plan_explode, plan_join};
use dodo_core::geom::{norm_angle, path_area};
use dodo_core::{DimensionKind, Document, Entity, EntityId, Geometry, Seg};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// 마지막으로 만든 요약. 문서 상태와 선택이 같으면 포인터가 움직여도 다시 계산하지 않는다.
pub(super) struct Cache {
    /// (문서, 이력 위치).
    key: (u64, u64),
    selection: Vec<EntityId>,
    value: Value,
}

impl Session {
    pub(super) fn selection_summary(&self) -> Value {
        let key = (self.document_serial, self.editor.history().position());
        let selection = self.editor.selection();
        if let Some(c) = self.summary.borrow().as_ref()
            && c.key == key
            && c.selection == selection
        {
            return c.value.clone();
        }
        let value = summarize(self.doc(), selection);
        self.summary.replace(Some(Cache { key, selection: selection.to_vec(), value: value.clone() }));
        value
    }
}

pub(super) fn kind(g: &Geometry) -> &'static str {
    match g {
        Geometry::Line { .. } => "line",
        Geometry::Circle { .. } => "circle",
        Geometry::Arc { .. } => "arc",
        Geometry::Polyline { .. } => "polyline",
        Geometry::Rectangle { .. } => "rectangle",
        Geometry::Dimension { .. } => "dimension",
        Geometry::Text { .. } => "text",
    }
}

fn summarize(doc: &Document, selection: &[EntityId]) -> Value {
    let entities: Vec<&Entity> = selection.iter().filter_map(|id| doc.entity(*id)).collect();
    let Some(first) = entities.first() else { return Value::Null };
    let mut counts = BTreeMap::<_, usize>::new();
    for e in &entities {
        *counts.entry(kind(&e.geometry)).or_default() += 1;
    }
    let b = bounds_of(doc, selection);
    let layer = Some(first.layer).filter(|l| entities.iter().all(|e| e.layer == *l));
    let construction = Some(first.construction).filter(|c| entities.iter().all(|e| e.construction == *c));
    // 실제 계획에서 고립된 객체를 제외한 첫 성분의 최소 ID를 읽는다.
    let join = plan_join(doc, selection).ok();
    let join_count = join.as_ref().map(|groups| groups.iter().map(|g| g.sources.len()).sum::<usize>());
    let explode_count = plan_explode(doc, selection).ok().map(|groups| groups.len());
    let join_base = join.as_ref().and_then(|groups| {
        if layer.is_some() && construction.is_some() {
            return None;
        }
        let base = doc.entity(*groups.first()?.sources.first()?)?;
        Some(json!({
            "layerName": doc.layer(base.layer)?.name,
            "construction": base.construction,
        }))
    });
    json!({
        "count": entities.len(),
        "counts": counts,
        "bounds": {
            "minX": b.min.x, "minY": b.min.y, "maxX": b.max.x, "maxY": b.max.y,
            "widthMm": b.size().x, "heightMm": b.size().y,
        },
        "layerId": layer,
        "construction": construction,
        // 실행할 때와 같은 계획으로 판정한다.
        "canJoin": join.is_some(),
        "joinBase": join_base,
        "joinCount": join_count,
        "canExplode": explode_count.is_some(),
        "explodeCount": explode_count,
        "entity": (entities.len() == 1).then(|| details(first)),
    })
}

/// 단일 선택의 종류별 치수. 표시용 반올림은 화면이 맡는다.
fn details(e: &Entity) -> Value {
    let g = &e.geometry;
    let mut value = match g {
        Geometry::Line { a, b } => {
            json!({"lengthMm": a.distance(*b), "angleDeg": norm_angle((*b - *a).to_angle()).to_degrees()})
        }
        Geometry::Circle { radius, .. } => json!({
            "radiusMm": radius,
            "circumferenceMm": std::f64::consts::TAU * radius,
            "areaMm2": std::f64::consts::PI * radius * radius,
        }),
        Geometry::Rectangle { width, height, rotation, .. } => json!({
            "widthMm": width, "heightMm": height, "rotationDeg": rotation.to_degrees(), "areaMm2": width * height,
        }),
        Geometry::Arc { radius, start, sweep, .. } => json!({
            "radiusMm": radius,
            "startDeg": norm_angle(*start).to_degrees(),
            "sweepDeg": sweep.to_degrees(),
            "arcLengthMm": radius * sweep,
        }),
        Geometry::Polyline { vertices, closed } => {
            let segs = g.segments();
            json!({
                "vertexCount": vertices.len(),
                "closed": closed,
                "canClose": g.can_close(),
                "lengthMm": segs.iter().map(Seg::length).sum::<f64>(),
                "areaMm2": closed.then(|| path_area(&segs).abs()),
            })
        }
        Geometry::Text { height, rotation, content, .. } => {
            json!({"content": content, "heightMm": height, "rotationDeg": rotation.to_degrees()})
        }
        Geometry::Dimension { dimension, .. } => json!({
            "dimensionKind": match dimension {
                DimensionKind::Linear { .. } => "linear",
                DimensionKind::Radius { .. } => "radius",
                DimensionKind::Angular { .. } => "angular",
                DimensionKind::Leader { .. } => "leader",
            },
            "displayValue": g.dimension_label().unwrap_or_default(),
        }),
    };
    value["id"] = e.id.into();
    value["kind"] = kind(g).into();
    value
}
