//! 글자 아틀라스. 숫자·라틴은 내장 고정폭 글꼴, 한글 등은 시스템 글꼴에서 필요할 때 읽는다.

use ab_glyph::{Font, FontRef, FontVec, Glyph, PxScale, ScaleFont, point};
use std::collections::HashMap;

pub const ATLAS_SIZE: u32 = 1024;
/// 이보다 큰 글자는 이 크기의 비트맵을 늘려 그린다.
const MAX_RASTER_PX: f32 = 96.0;

/// Android와 macOS의 한글 지원 글꼴 후보(경로, 컬렉션 번호).
const SYSTEM_FONTS: [(&str, u32); 8] = [
    ("/system/fonts/NotoSansCJK-Regular.ttc", 1),
    ("/system/fonts/NotoSansCJK-Regular.ttc", 0),
    ("/system/fonts/NotoSansKR-Regular.otf", 0),
    ("/system/fonts/NotoSansKR-Regular.ttf", 0),
    ("/system/fonts/SEC-Korean.ttf", 0),
    ("/system/fonts/DroidSansFallback.ttf", 0),
    ("/system/fonts/Roboto-Regular.ttf", 0),
    ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
];

/// 기준선 왼쪽을 원점으로 한 글자 사각형. 크기는 요청한 글자 높이(px) 기준이다.
#[derive(Debug, Clone, Copy)]
pub struct GlyphQuad {
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
}

#[derive(Clone, Copy)]
struct Cached {
    quad: Option<GlyphQuad>,
    advance: f32,
}

pub struct FontAtlas {
    builtin: FontRef<'static>,
    system: Option<Vec<FontVec>>,
    glyphs: HashMap<(char, u32), Cached>,
    pub pixels: Vec<u8>,
    pub dirty: bool,
    pub overflowed: bool,
    pen: [u32; 2],
    row_height: u32,
}

impl FontAtlas {
    pub fn new() -> Self {
        Self {
            builtin: FontRef::try_from_slice(epaint_default_fonts::HACK_REGULAR).expect("내장 글꼴은 유효하다"),
            system: None,
            glyphs: HashMap::new(),
            pixels: vec![0; (ATLAS_SIZE * ATLAS_SIZE) as usize],
            dirty: true,
            overflowed: false,
            pen: [1, 1],
            row_height: 0,
        }
    }

    /// 가득 찬 아틀라스를 비운다. 이미 만든 사각형은 모두 무효가 된다.
    pub fn clear(&mut self) {
        self.glyphs.clear();
        self.pixels.fill(0);
        self.pen = [1, 1];
        self.row_height = 0;
        self.overflowed = false;
        self.dirty = true;
    }

    /// 문자열을 배치하고 전체 폭(px)을 반환한다. `size`는 em 높이다.
    pub fn layout(&mut self, text: &str, size: f32, mut emit: impl FnMut(GlyphQuad)) -> f32 {
        let raster = size.clamp(6.0, MAX_RASTER_PX).ceil();
        let k = size / raster;
        let mut x = 0.0;
        for c in text.chars().filter(|c| !c.is_control()) {
            let g = self.glyph(c, raster as u32);
            if let Some(q) = g.quad {
                emit(GlyphQuad { min: [x + q.min[0] * k, q.min[1] * k], max: [x + q.max[0] * k, q.max[1] * k], ..q });
            }
            x += g.advance * k;
        }
        x
    }

    pub fn width(&mut self, text: &str, size: f32) -> f32 {
        self.layout(text, size, |_| {})
    }

    fn glyph(&mut self, c: char, px: u32) -> Cached {
        if let Some(g) = self.glyphs.get(&(c, px)) {
            return *g;
        }
        let g = self.rasterize(c, px as f32);
        if !self.overflowed {
            self.glyphs.insert((c, px), g);
        }
        g
    }

    fn rasterize(&mut self, c: char, px: f32) -> Cached {
        if self.builtin.glyph_id(c).0 != 0 {
            let font = self.builtin.clone();
            return self.draw(&font, c, px);
        }
        let fonts = self.system.take().unwrap_or_else(|| {
            SYSTEM_FONTS
                .iter()
                .filter_map(|&(path, index)| FontVec::try_from_vec_and_index(std::fs::read(path).ok()?, index).ok())
                .collect()
        });
        let result = match fonts.iter().find(|f| f.glyph_id(c).0 != 0) {
            Some(f) => self.draw(f, c, px),
            None => {
                let font = self.builtin.clone();
                self.draw(&font, c, px) // 빠진 글자 상자
            }
        };
        self.system = Some(fonts);
        result
    }

    fn draw(&mut self, font: &impl Font, c: char, px: f32) -> Cached {
        let units = font.units_per_em().unwrap_or(1000.0);
        let scale = PxScale::from(px * font.height_unscaled() / units);
        let id = font.glyph_id(c);
        let advance = font.as_scaled(scale).h_advance(id);
        let glyph = Glyph { id, scale, position: point(0.0, 0.0) };
        let Some(outline) = font.outline_glyph(glyph) else { return Cached { quad: None, advance } };
        let b = outline.px_bounds();
        let (w, h) = (b.width().ceil() as u32, b.height().ceil() as u32);
        let Some([x, y]) = self.allocate(w, h) else {
            self.overflowed = true;
            return Cached { quad: None, advance };
        };
        outline.draw(|gx, gy, v| {
            if gx < w && gy < h {
                self.pixels[((y + gy) * ATLAS_SIZE + x + gx) as usize] = (v.clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
        self.dirty = true;
        let uv = |x: u32, y: u32| [x as f32 / ATLAS_SIZE as f32, y as f32 / ATLAS_SIZE as f32];
        let quad = GlyphQuad {
            min: [b.min.x, b.min.y],
            max: [b.min.x + w as f32, b.min.y + h as f32],
            uv_min: uv(x, y),
            uv_max: uv(x + w, y + h),
        };
        Cached { quad: Some(quad), advance }
    }

    fn allocate(&mut self, w: u32, h: u32) -> Option<[u32; 2]> {
        if self.pen[0] + w + 1 > ATLAS_SIZE {
            self.pen = [1, self.pen[1] + self.row_height + 1];
            self.row_height = 0;
        }
        if self.pen[0] + w + 1 > ATLAS_SIZE || self.pen[1] + h + 1 > ATLAS_SIZE {
            return None;
        }
        let at = self.pen;
        self.pen[0] += w + 1;
        self.row_height = self.row_height.max(h);
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_glyphs_and_recovers_from_overflow() {
        let mut a = FontAtlas::new();
        let mut quads = 0;
        let w = a.layout("4×Ø14 90.00°", 13.0, |_| quads += 1);
        assert!(w > 60.0 && quads == 11, "{w} {quads}");
        a.dirty = false;
        a.width("4×Ø14", 13.0);
        assert!(!a.dirty, "같은 글자는 다시 그리지 않는다");
        for px in 40..96 {
            a.width("0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ", px as f32);
        }
        assert!(a.overflowed);
        a.clear();
        assert!(a.width("0", 90.0) > 0.0 && !a.overflowed);
    }
}
