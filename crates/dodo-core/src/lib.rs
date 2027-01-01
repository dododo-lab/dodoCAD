//! dodoCAD 커널.
//!
//! 단위는 mm, 좌표는 `f64`, 2D 문서가 단일 원본이다. 돌출 메시와 공간 인덱스는 문서에서 파생한다.

pub mod camera;
pub mod document;
pub mod dwg_io;
pub mod dxf_io;
pub mod edit;
pub mod entity;
pub mod error;
pub mod extrude;
pub mod geom;
pub mod history;
pub mod json_io;
pub mod pdf_io;
pub mod sample;
pub mod select;
pub mod snap;
pub mod stl;

pub use camera::{Camera2D, Camera3D, ViewPreset};
pub use document::{Document, Layer, LineType};
pub use edit::{Command, Editor};
pub use entity::{DimensionKind, Entity, Geometry, PolyVertex};
pub use error::{CadError, Result};
pub use extrude::Mesh;
pub use geom::{Aabb, Seg, Similarity};
pub use select::BoxMode;
pub use snap::{SnapHit, SnapKind, SnapQuery, SnapSettings};

pub type EntityId = u64;
pub type LayerId = u64;
/// 커널 전역에서 쓰는 2D 벡터.
pub type Vec2 = glam::DVec2;
