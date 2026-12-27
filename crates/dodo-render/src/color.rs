//! 디자인 토큰과 sRGB → 선형 변환.

use dodo_core::SnapKind;

pub type Rgba = [f32; 4];

pub const BACKGROUND: u32 = 0x0F141B;
pub const GRID_MINOR: u32 = 0x192330;
pub const GRID_MAJOR: u32 = 0x273644;
pub const X_AXIS: u32 = 0xFF737C;
pub const Y_AXIS: u32 = 0x60D599;
pub const LOCKED: u32 = 0x718399;
pub const HIGHLIGHT: u32 = 0xFFF28C;
pub const PRIMARY: u32 = 0x50E4CF;
pub const TRACKING: u32 = 0xF1B971;
pub const MIRROR_AXIS: u32 = 0x71CEFF;
pub const EDIT_POINT: u32 = 0x71CEFF;
pub const CROSSHAIR: u32 = 0xE7F2FF;
pub const PROFILE_FILL: u32 = 0x274862;
pub const WINDOW_BOX: u32 = 0x529FFF;
pub const CROSSING_BOX: u32 = 0x63ED99;
pub const OUTLINE_VARIANT: u32 = 0x2B394A;
/// PDF 영역 바깥을 덮는 마스크와 확정 표식의 속.
pub const PDF_MASK: u32 = 0x05090D;
pub const PDF_HANDLE_CORE: u32 = 0x092126;

fn channel(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// 0xRRGGBB와 알파를 선형 RGB로 바꾼다. sRGB 타깃이 기록할 때 한 번 인코딩한다.
pub fn linear(hex: u32, alpha: f32) -> Rgba {
    linear_rgb([(hex >> 16) as u8, (hex >> 8) as u8, hex as u8], alpha)
}

pub fn linear_rgb([r, g, b]: [u8; 3], alpha: f32) -> Rgba {
    [channel(r), channel(g), channel(b), alpha]
}

pub fn snap(kind: SnapKind) -> u32 {
    match kind {
        SnapKind::Endpoint => 0x63ED99,
        SnapKind::Midpoint => 0x48DDFF,
        SnapKind::Center => 0xFFAB58,
        SnapKind::Quadrant => 0xC19AFF,
        SnapKind::Intersection => 0xFFE16B,
        SnapKind::Perpendicular => 0xFF91CE,
        SnapKind::Grid => 0x99BAFF,
        SnapKind::Ortho => 0xF5F8FF,
        SnapKind::Polar => 0xF1B971,
    }
}
