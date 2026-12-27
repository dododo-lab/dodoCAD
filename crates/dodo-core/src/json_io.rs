//! `.dodo.json` 문서 형식.

use crate::{CadError, Camera2D, Document, Entity, EntityId, Layer, LayerId, Result};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

pub const FORMAT: &str = "dodocad";
pub const VERSION: u64 = 1;
/// 손상되거나 악의적인 파일이 메모리를 소진하지 못하도록 하는 입력 상한.
pub const MAX_INPUT_BYTES: usize = 128 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct File<'a> {
    format: Cow<'a, str>,
    version: u64,
    unit: Cow<'a, str>,
    name: Cow<'a, str>,
    camera: Camera2D,
    height_mm: f64,
    /// v0.2에서 추가했다. 이전 문서에는 없다.
    #[serde(default = "default_grid_step")]
    grid_step_mm: f64,
    active_layer: Option<LayerId>,
    next_id: EntityId,
    layers: Cow<'a, [Layer]>,
    entities: Vec<Cow<'a, Entity>>,
}

fn default_grid_step() -> f64 {
    crate::document::DEFAULT_GRID_STEP_MM
}

pub fn save(doc: &Document) -> Result<Vec<u8>> {
    let file = File {
        format: FORMAT.into(),
        version: VERSION,
        unit: "mm".into(),
        name: doc.name.as_str().into(),
        camera: doc.camera,
        height_mm: doc.height_mm,
        grid_step_mm: doc.grid_step_mm(),
        active_layer: doc.active_layer,
        next_id: doc.next_id,
        layers: doc.layers.as_slice().into(),
        entities: doc.entities().map(Cow::Borrowed).collect(),
    };
    serde_json::to_vec_pretty(&file).map_err(|e| CadError::Json(e.to_string()))
}

pub fn load(data: &[u8]) -> Result<Document> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u64,
    }
    if data.len() > MAX_INPUT_BYTES {
        return Err(CadError::Json("파일이 너무 큽니다".into()));
    }
    let json = |e: serde_json::Error| CadError::Json(e.to_string());
    let head: Head = serde_json::from_slice(data).map_err(json)?;
    if head.format != FORMAT {
        return Err(CadError::Json("dodoCAD 문서가 아닙니다".into()));
    }
    if head.version != VERSION {
        return Err(CadError::UnsupportedVersion(head.version));
    }
    let f: File = serde_json::from_slice(data).map_err(json)?;
    if f.unit != "mm" {
        return Err(CadError::Json(format!("지원하지 않는 단위입니다: {}", f.unit)));
    }
    let mut doc = Document::from_parts(
        f.name.into_owned(),
        f.camera,
        f.layers.into_owned(),
        f.active_layer,
        f.height_mm,
        f.next_id,
        f.entities.into_iter().map(Cow::into_owned).collect(),
    )?;
    doc.set_grid_step(f.grid_step_mm).map_err(|e| CadError::Json(e.to_string()))?;
    Ok(doc)
}
