//! 표준 샘플의 고정 시점 미리보기. 예제와 회귀 테스트가 같은 장면을 쓴다.

use crate::gpu::RenderError;
use crate::offscreen::{Image, Offscreen};
use crate::renderer::{Frame, Scene3D};
use crate::scene2d::{Cursor, Loupe, Overlay, Scene2D};
use dodo_core::{Camera3D, Document, Mesh, SnapKind, Vec2, extrude, sample};

pub const WIDTH: u32 = 1600;
pub const HEIGHT: u32 = 1000;

pub struct Preview {
    pub doc: Document,
    pub mesh: Mesh,
}

impl Default for Preview {
    fn default() -> Self {
        let doc = sample::bracket();
        let mesh = extrude::extrude_document(&doc, None).expect("표준 샘플은 항상 돌출할 수 있다");
        Self { doc, mesh }
    }
}

impl Preview {
    pub fn viewport() -> Vec2 {
        Vec2::new(f64::from(WIDTH), f64::from(HEIGHT))
    }

    pub fn camera_3d(&self) -> Camera3D {
        let (lo, hi) = self.mesh.bounds().unwrap_or_default();
        Camera3D::fit(lo, hi, f64::from(WIDTH) / f64::from(HEIGHT))
    }

    /// 슬롯을 선택하고 우상단 볼트 홀 중심에 스냅한 상태.
    pub fn render_2d(&self, target: &mut Offscreen) -> Result<Image, RenderError> {
        let px = self.doc.camera.world_to_screen(Vec2::new(60.0, 25.0), Self::viewport());
        let overlay = Overlay {
            cursor: Some(Cursor { px, touch_px: Some(px + Vec2::new(0.0, 48.0)), snap: Some(SnapKind::Center) }),
            loupe: Some(Loupe {
                center_px: px + Vec2::new(-128.0, -48.0),
                focus_px: px,
                diameter_px: 104.0,
                zoom: 2.5,
            }),
            ..Default::default()
        };
        let slot = self.doc.hit_test(Vec2::new(0.0, 11.0), 0.5);
        let scene = Scene2D {
            doc: &self.doc,
            camera: self.doc.camera,
            selection: slot.as_slice(),
            overlay: &overlay,
            profile: Some(&self.mesh),
            show_grid: true,
            density: 1.0,
        };
        target.render(&Frame::Plan(scene), WIDTH, HEIGHT)
    }

    pub fn render_3d(&self, target: &mut Offscreen) -> Result<Image, RenderError> {
        let scene = Scene3D {
            mesh: &self.mesh,
            mesh_revision: 1,
            camera: self.camera_3d(),
            grid_step_mm: self.doc.grid_step_mm(),
            show_grid: true,
            density: 1.0,
        };
        target.render(&Frame::Solid(scene), WIDTH, HEIGHT)
    }
}
