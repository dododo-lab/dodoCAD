//! dodoCAD 렌더러. Android 창과 헤드리스 텍스처가 같은 패스를 공유한다.

pub mod color;
mod draw_list;
mod font;
mod gpu;
pub mod offscreen;
pub mod preview;
mod renderer;
mod scene2d;
pub mod window;

pub use gpu::{Gpu, GpuOptions, RenderError};
pub use renderer::{Frame, Renderer, Scene3D};
pub use scene2d::{Cursor, Loupe, Overlay, PdfCaptureOverlay, Scene2D, SelectionBox};

/// 통합된 WGSL 원본(검증 테스트용).
pub const SHADERS: [(&str, &str); 6] = [
    ("grid", include_str!("shaders/grid.wgsl")),
    ("cad_2d", include_str!("shaders/cad_2d.wgsl")),
    ("triangles", include_str!("shaders/triangles.wgsl")),
    ("extrude_3d", include_str!("shaders/extrude_3d.wgsl")),
    ("scene_3d", include_str!("shaders/scene_3d.wgsl")),
    ("blit", include_str!("shaders/blit.wgsl")),
];
