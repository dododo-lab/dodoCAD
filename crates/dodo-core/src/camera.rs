use crate::{Aabb, Vec2};
use glam::{DMat4, DVec3, DVec4};
use serde::{Deserialize, Serialize};

/// 직교 2D 카메라. 화면은 좌상단 원점·+Y 아래, 월드는 +Y 위.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Camera2D {
    pub center: Vec2,
    pub px_per_mm: f64,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self { center: Vec2::ZERO, px_per_mm: 4.0 }
    }
}

impl Camera2D {
    pub const MIN_SCALE: f64 = 1e-4;
    pub const MAX_SCALE: f64 = 1e5;

    pub fn is_valid(&self) -> bool {
        self.center.is_finite()
            && self.center.abs().max_element() <= 1e9
            && (Self::MIN_SCALE..=Self::MAX_SCALE).contains(&self.px_per_mm)
    }
    pub fn fit(bounds: Aabb, viewport: Vec2, padding_px: f64) -> Self {
        let room = (viewport - Vec2::splat(2.0 * padding_px)).max(viewport * 0.25).max(Vec2::ONE);
        let scale = (room / bounds.size().max(Vec2::splat(1e-3))).min_element();
        Self { center: bounds.center(), px_per_mm: scale.clamp(Self::MIN_SCALE, Self::MAX_SCALE) }
    }
    pub fn world_to_screen(&self, p: Vec2, viewport: Vec2) -> Vec2 {
        (p - self.center) * Vec2::new(self.px_per_mm, -self.px_per_mm) + viewport * 0.5
    }
    pub fn screen_to_world(&self, p: Vec2, viewport: Vec2) -> Vec2 {
        self.center + (p - viewport * 0.5) / Vec2::new(self.px_per_mm, -self.px_per_mm)
    }
    pub fn pan_px(&mut self, delta: Vec2) {
        self.center -= delta / Vec2::new(self.px_per_mm, -self.px_per_mm);
    }
    /// `anchor` 픽셀 아래의 월드 점을 고정한 채 배율을 바꾼다.
    pub fn zoom_at(&mut self, anchor: Vec2, factor: f64, viewport: Vec2) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let world = self.screen_to_world(anchor, viewport);
        self.px_per_mm = (self.px_per_mm * factor).clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        self.center += world - self.screen_to_world(anchor, viewport);
    }
    pub fn visible_area(&self, viewport: Vec2, margin_px: f64) -> Aabb {
        let half = (viewport * 0.5 + Vec2::splat(margin_px)) / self.px_per_mm;
        Aabb { min: self.center - half, max: self.center + half }
    }
}

/// 3D 표준 시점. 평면·정면·측면은 오빗 한계 안에서 가장 가까운 각도다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPreset {
    Iso,
    Top,
    Front,
    Right,
}

impl ViewPreset {
    pub const ALL: [(Self, &'static str); 4] =
        [(Self::Iso, "iso"), (Self::Top, "top"), (Self::Front, "front"), (Self::Right, "right")];

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(p, _)| *p)
    }
    /// (방위각, 고도) 라디안.
    pub fn angles(self) -> (f64, f64) {
        let (low, high) = (Camera3D::PITCH.0.to_radians(), Camera3D::PITCH.1.to_radians());
        match self {
            Self::Iso => Camera3D::ISO,
            Self::Top => (0.0, high),
            Self::Front => (0.0, low),
            Self::Right => (std::f64::consts::FRAC_PI_2, low),
        }
    }
}

/// 중심을 바라보는 우수계 원근 카메라(+Z 위).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera3D {
    pub target: DVec3,
    /// 방위각(라디안). 0이면 −Y 방향에서 바라본다.
    pub yaw: f64,
    /// 고도(라디안), 5~85°.
    pub pitch: f64,
    pub distance: f64,
    /// 근·원평면 계산에 쓰는 장면 반경.
    pub scene_radius: f64,
}

impl Camera3D {
    pub const FOV_Y: f64 = 40.0 * std::f64::consts::PI / 180.0;
    const PITCH: (f64, f64) = (5.0, 85.0);
    /// 맞춤의 기본 등각 시점(방위각, 고도).
    const ISO: (f64, f64) = (0.55, 0.82);

    pub fn fit(min: DVec3, max: DVec3, aspect: f64) -> Self {
        let radius = ((max - min).length() * 0.5).max(1e-3);
        let half = (Self::FOV_Y * 0.5).min(((Self::FOV_Y * 0.5).tan() * aspect.max(0.05)).atan());
        Self {
            target: (min + max) * 0.5,
            yaw: Self::ISO.0,
            pitch: Self::ISO.1,
            distance: radius / half.sin() * 1.02,
            scene_radius: radius,
        }
    }
    /// 대상과 거리는 두고 바라보는 방향만 바꾼다.
    pub fn facing(self, (yaw, pitch): (f64, f64)) -> Self {
        Self { yaw, pitch, ..self }
    }
    pub fn eye(&self) -> DVec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + DVec3::new(sy * cp, -cy * cp, sp) * self.distance
    }
    pub fn orbit(&mut self, yaw: f64, pitch: f64) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f64::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(Self::PITCH.0.to_radians(), Self::PITCH.1.to_radians());
    }
    pub fn zoom(&mut self, factor: f64) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance / factor).clamp(self.scene_radius * 1.05, self.scene_radius * 40.0);
        }
    }
    /// `anchor` 픽셀 아래, 회전 중심을 지나는 화면 평행 평면의 점을 고정한 채 거리를 바꾼다.
    pub fn zoom_at(&mut self, anchor: Vec2, factor: f64, viewport: Vec2) {
        let from_center = anchor - viewport * 0.5;
        self.pan_px(-from_center, viewport.y);
        self.zoom(factor);
        self.pan_px(from_center, viewport.y);
    }
    pub fn pan_px(&mut self, delta: Vec2, viewport_height: f64) {
        let mm = 2.0 * self.distance * (Self::FOV_Y * 0.5).tan() / viewport_height.max(1.0);
        let forward = (self.target - self.eye()).normalize();
        let right = forward.cross(DVec3::Z).normalize();
        let up = right.cross(forward);
        self.target += (-right * delta.x + up * delta.y) * mm;
    }
    pub fn view(&self) -> DMat4 {
        let eye = self.eye();
        let back = (eye - self.target).normalize();
        let right = DVec3::Z.cross(back).normalize();
        let up = back.cross(right);
        DMat4::from_cols(
            DVec4::new(right.x, up.x, back.x, 0.0),
            DVec4::new(right.y, up.y, back.y, 0.0),
            DVec4::new(right.z, up.z, back.z, 0.0),
            DVec4::new(-right.dot(eye), -up.dot(eye), -back.dot(eye), 1.0),
        )
    }
    /// 깊이 범위 0~1.
    pub fn projection(&self, aspect: f64) -> DMat4 {
        // 대상을 팬으로 옮겨도 잘리지 않도록 반경에 여유를 둔다.
        let near = (self.distance - self.scene_radius * 1.5).max(self.distance * 0.02);
        let far = self.distance + self.scene_radius * 60.0;
        let f = 1.0 / (Self::FOV_Y * 0.5).tan();
        DMat4::from_cols(
            DVec4::new(f / aspect, 0.0, 0.0, 0.0),
            DVec4::new(0.0, f, 0.0, 0.0),
            DVec4::new(0.0, 0.0, far / (near - far), -1.0),
            DVec4::new(0.0, 0.0, near * far / (near - far), 0.0),
        )
    }
    pub fn project(&self, p: DVec3, viewport: Vec2) -> Option<Vec2> {
        let c: DVec4 = self.projection(viewport.x / viewport.y) * self.view() * p.extend(1.0);
        (c.w > 0.0).then(|| Vec2::new((c.x / c.w + 1.0) * 0.5 * viewport.x, (1.0 - c.y / c.w) * 0.5 * viewport.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_within_micro_mm() {
        let vp = Vec2::new(1600.0, 1000.0);
        for scale in [0.05, 1.0, 7.3, 900.0] {
            let cam = Camera2D { center: Vec2::new(12.5, -7.25), px_per_mm: scale };
            for p in [Vec2::new(-80.0, -45.0), Vec2::new(80.0, 45.0), Vec2::new(60.0, 25.0)] {
                let back = cam.screen_to_world(cam.world_to_screen(p, vp), vp);
                assert!(back.distance(p) <= 1e-6);
            }
        }
    }

    #[test]
    fn zoom_keeps_anchor() {
        let vp = Vec2::new(1080.0, 2000.0);
        let mut cam = Camera2D::default();
        let anchor = Vec2::new(200.0, 1500.0);
        let before = cam.screen_to_world(anchor, vp);
        cam.zoom_at(anchor, 3.7, vp);
        assert!(before.distance(cam.screen_to_world(anchor, vp)) < 1e-9);
        let c = cam;
        cam.zoom_at(anchor, f64::NAN, vp);
        assert_eq!(c, cam);
    }

    #[test]
    fn camera3d_zoom_keeps_pivot_plane_anchor() {
        let vp = Vec2::new(1600.0, 1000.0);
        let fit = Camera3D::fit(DVec3::new(-80.0, -45.0, 0.0), DVec3::new(80.0, 45.0, 18.0), 1.6);
        let anchor = Vec2::new(1250.0, 280.0);
        // 기준점을 화면 중앙으로 옮긴 카메라의 대상이 곧 기준점 아래의 평면 위 점이다.
        let under = |c: &Camera3D| {
            let mut c = *c;
            c.pan_px(vp * 0.5 - anchor, vp.y);
            c.target
        };
        let point = under(&fit);
        assert!(fit.project(point, vp).unwrap().distance(anchor) < 1e-6);
        for factor in [1.4, 0.6, 1e6, 1e-6] {
            let mut c = fit;
            c.zoom_at(anchor, factor, vp);
            assert_ne!(c.distance, fit.distance);
            assert!(c.project(point, vp).unwrap().distance(anchor) < 1e-6, "배율 {factor}");
        }
        let mut c = fit;
        c.zoom_at(anchor, f64::NAN, vp);
        assert_eq!(c.distance, fit.distance);
    }

    /// 표준 시점은 오빗 한계 안이라 이어서 돌려도 튀지 않고, 어떤 화면비에서도 바닥 계산에 쓸 역행렬이 있다.
    #[test]
    fn presets_face_their_side_and_stay_invertible() {
        use std::f64::consts::FRAC_PI_2;
        let angle = |name: &str| ViewPreset::parse(name).unwrap().angles();
        assert_eq!(angle("iso"), (0.55, 0.82));
        assert_eq!(angle("top"), (0.0, 85f64.to_radians()));
        assert_eq!(angle("front"), (0.0, 5f64.to_radians()));
        assert_eq!(angle("right"), (FRAC_PI_2, 5f64.to_radians()));
        assert_eq!(ViewPreset::parse("back"), None);
        for far in [0.0, 9e8] {
            let (lo, hi) = (DVec3::new(far - 80.0, -45.0, 0.0), DVec3::new(far + 80.0, 45.0, 18.0));
            for (aspect, (preset, name)) in [0.05, 0.4, 1.0, 2.4, 12.0].into_iter().zip(ViewPreset::ALL.iter().cycle())
            {
                let fit = Camera3D::fit(lo, hi, aspect);
                let c = fit.facing(preset.angles());
                assert_eq!((c.target, c.distance), (fit.target, fit.distance));
                let mut turned = c;
                turned.orbit(0.0, 0.0);
                assert!((turned.yaw - c.yaw).abs() < 1e-12 && turned.pitch == c.pitch, "{name}");
                let vp = Vec2::new(1000.0 * aspect, 1000.0);
                assert!(c.project(c.target, vp).unwrap().distance(vp * 0.5) < 1e-3);
                let mut local = c;
                local.target -= (lo + hi) * 0.5;
                assert!((local.projection(aspect) * local.view()).inverse().is_finite());
            }
        }
        let fit = Camera3D::fit(DVec3::splat(-1.0), DVec3::ONE, 1.0);
        let back = |p: ViewPreset| (fit.facing(p.angles()).eye() - fit.target).normalize();
        assert!(
            back(ViewPreset::Top).z > 0.99 && back(ViewPreset::Front).y < -0.99 && back(ViewPreset::Right).x > 0.99
        );
    }

    #[test]
    fn camera3d_projects_target_to_center() {
        let mut c = Camera3D::fit(DVec3::new(-80.0, -45.0, 0.0), DVec3::new(80.0, 45.0, 18.0), 1.6);
        c.orbit(1.0, 9.0);
        assert!(c.pitch <= 85f64.to_radians());
        let vp = Vec2::new(1600.0, 1000.0);
        assert!(c.project(c.target, vp).unwrap().distance(vp * 0.5) < 1e-6);
        let above = c.project(c.target + DVec3::Z, vp).unwrap();
        assert!(above.y < 500.0, "+Z는 화면 위쪽이어야 한다");
    }
}
