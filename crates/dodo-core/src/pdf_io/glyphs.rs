//! PDF 기본 글꼴(Helvetica WinAnsi)에 없는 한글·한자·기호를 시스템 글꼴의 벡터 외곽선(Form XObject)으로 출력한다.
//!
//! 외부 C 의존성 없이 `ttf-parser`만 사용하며, 같은 글리프는 PDF 문서당 한 번만 저장해 `/G<id> Do`로 재사용한다.

use super::{CP1252_HIGH, WIDTHS, decimal};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::OnceLock;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// 플랫폼별 한글·유니코드 시스템 글꼴 후보.
/// `.ttc` 컬렉션은 아래 `preferred_indices()` 순서대로 한국어 페이스를 먼저 검사한다.
const SYSTEM_FONTS: &[&str] = &[
    // Android
    "/system/fonts/NotoSansCJK-Regular.ttc",
    "/system/fonts/NotoSansKR-Regular.otf",
    "/system/fonts/NotoSansKR-Regular.ttf",
    "/system/fonts/SEC-Korean.ttf",
    "/system/fonts/DroidSansFallback.ttf",
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
    "/system/fonts/NotoSansSymbols-Regular-Subsetted2.ttf",
    "/system/fonts/Roboto-Regular.ttf",
    // macOS
    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    // Linux
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

/// 글꼴 바이트와 [`preferred_indices`]의 결과. 처음 쓸 때 한 번만 읽고 프로세스가 끝날 때까지 재사용한다.
fn system_font_blobs() -> &'static [(Vec<u8>, Vec<u32>)] {
    static FONTS: OnceLock<Vec<(Vec<u8>, Vec<u32>)>> = OnceLock::new();
    FONTS.get_or_init(|| {
        SYSTEM_FONTS
            .iter()
            .filter_map(|path| {
                let bytes = std::fs::read(path).ok()?;
                let _ = Face::parse(&bytes, 0).ok()?;
                let faces = preferred_indices(&bytes);
                Some((bytes, faces))
            })
            .collect()
    })
}

/// `.ttc` 컬렉션에서 한국어 글꼴 페이스를 먼저 시도할 인덱스 목록.
fn preferred_indices(bytes: &[u8]) -> Vec<u32> {
    let count = ttf_parser::fonts_in_collection(bytes).unwrap_or(1);
    if count <= 1 {
        return vec![0];
    }
    let mut order = Vec::with_capacity(count as usize);
    // NotoSansCJK-Regular.ttc는 보통 0=JP, 1=KR, 2=SC, 3=TC 순서다.
    if count > 1 {
        order.push(1);
    }
    order.push(0);
    for i in 2..count {
        order.push(i);
    }
    order
}

/// WinAnsi(CP1252) 한 바이트로 표현 가능하면 반환한다.
pub(super) fn to_win_ansi(c: char) -> Option<u8> {
    match c {
        ' '..='~' | '\u{A0}'..='\u{FF}' => Some(c as u8),
        _ => CP1252_HIGH.iter().position(|&h| h == c).map(|i| 0x80 + i as u8),
    }
}

pub(super) fn win_ansi_width(bytes: &[u8]) -> f64 {
    bytes.iter().map(|&b| f64::from(WIDTHS[usize::from(b.max(0x20)) - 0x20])).sum::<f64>() / 1000.0
}

pub(super) struct FormGlyph {
    pub(super) stream: String,
    pub(super) bbox: [f64; 4],
}

pub(super) enum TextPiece {
    WinAnsi(Vec<u8>),
    /// `xobj`가 `None`이면 공백처럼 외곽선이 없는 글자이며 `advance`만큼만 이동한다.
    Outline {
        xobj: Option<usize>,
        advance: f64,
    },
}

pub(super) struct PreparedText {
    pub(super) pieces: Vec<TextPiece>,
    /// 글꼴 크기 1(em)에 대한 전체 폭.
    pub(super) width_em: f64,
}

impl PreparedText {
    pub(super) fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }
}

#[derive(Default)]
pub(super) struct GlyphBank {
    pub(super) glyphs: Vec<FormGlyph>,
    by_key: HashMap<(usize, u32, u16), (Option<usize>, f64)>,
    by_char: HashMap<char, Option<(Option<usize>, f64)>>,
}

impl GlyphBank {
    /// 유니코드 문자열을 WinAnsi 텍스트 조각과 중복 제거된 벡터 글리프 조각으로 나눈다.
    /// 시스템 글꼴에도 없는 문자만 `?`로 바꾸고 `missing`을 증가시킨다.
    pub(super) fn prepare(&mut self, text: &str, missing: &mut usize) -> PreparedText {
        let mut pieces: Vec<TextPiece> = vec![];
        let mut win_buf: Vec<u8> = vec![];
        let mut width_em = 0.0;

        let flush = |pieces: &mut Vec<TextPiece>, win_buf: &mut Vec<u8>| {
            if !win_buf.is_empty() {
                pieces.push(TextPiece::WinAnsi(std::mem::take(win_buf)));
            }
        };

        for c in text.chars() {
            if let Some(b) = to_win_ansi(c) {
                win_buf.push(b);
                width_em += f64::from(WIDTHS[usize::from(b.max(0x20)) - 0x20]) / 1000.0;
            } else if c.is_control() {
                win_buf.push(b' ');
                width_em += f64::from(WIDTHS[0]) / 1000.0;
            } else if let Some((xobj, advance)) = self.lookup(c) {
                flush(&mut pieces, &mut win_buf);
                pieces.push(TextPiece::Outline { xobj, advance });
                width_em += advance;
            } else {
                *missing += 1;
                win_buf.push(b'?');
                width_em += f64::from(WIDTHS[usize::from(b'?') - 0x20]) / 1000.0;
            }
        }
        flush(&mut pieces, &mut win_buf);
        PreparedText { pieces, width_em }
    }

    /// `max_em` 폭(글꼴 크기 1 기준)을 넘으면 끝을 `...`으로 안전하게 잘라 준비된 문자열을 돌려준다.
    pub(super) fn ellipsize(&mut self, text: &str, max_em: f64, missing: &mut usize) -> PreparedText {
        let full = self.prepare(text, missing);
        if full.width_em <= max_em {
            return full;
        }
        let dots_w = win_ansi_width(b"...");
        let room = (max_em - dots_w).max(0.0);
        let mut kept = String::new();
        let mut acc = 0.0;
        let mut dummy = 0;
        for c in text.chars() {
            let cw = if let Some(b) = to_win_ansi(c) {
                f64::from(WIDTHS[usize::from(b.max(0x20)) - 0x20]) / 1000.0
            } else if c.is_control() {
                f64::from(WIDTHS[0]) / 1000.0
            } else if let Some((_, adv)) = self.lookup(c) {
                adv
            } else {
                f64::from(WIDTHS[usize::from(b'?') - 0x20]) / 1000.0
            };
            if acc + cw > room {
                break;
            }
            kept.push(c);
            acc += cw;
        }
        kept.push_str("...");
        self.prepare(&kept, &mut dummy)
    }

    fn lookup(&mut self, c: char) -> Option<(Option<usize>, f64)> {
        if let Some(&cached) = self.by_char.get(&c) {
            return cached;
        }
        let found = self.extract(c);
        self.by_char.insert(c, found);
        found
    }

    fn extract(&mut self, c: char) -> Option<(Option<usize>, f64)> {
        let blobs = system_font_blobs();
        for (font_idx, (bytes, faces)) in blobs.iter().enumerate() {
            for &face_idx in faces {
                let Ok(face) = Face::parse(bytes, face_idx) else { continue };
                let Some(gid) = face.glyph_index(c) else { continue };
                let key = (font_idx, face_idx, gid.0);
                if let Some(&entry) = self.by_key.get(&key) {
                    return Some(entry);
                }
                let entry = build_form_glyph(&face, gid);
                let stored = match entry {
                    Some(form) => {
                        let xobj_id = self.glyphs.len();
                        self.glyphs.push(form.0);
                        (Some(xobj_id), form.1)
                    }
                    None => {
                        let em = f64::from(face.units_per_em().max(1));
                        let advance = f64::from(face.glyph_hor_advance(gid).unwrap_or(0)) / em;
                        (None, advance)
                    }
                };
                self.by_key.insert(key, stored);
                return Some(stored);
            }
        }
        None
    }
}

fn build_form_glyph(face: &Face<'_>, gid: GlyphId) -> Option<(FormGlyph, f64)> {
    let em = f64::from(face.units_per_em().max(1));
    let advance = f64::from(face.glyph_hor_advance(gid).unwrap_or(face.units_per_em())) / em;
    let mut builder = PdfOutline { em, stream: String::new(), cur: [0.0, 0.0] };
    let rect = face.outline_glyph(gid, &mut builder)?;
    if builder.stream.is_empty() {
        return None;
    }
    // `f*`(even-odd fill)로 한글 ㅇ/ㅁ/ㅂ 및 기호 내부 구멍을 TrueType·CFF 모두에서 정확히 뚫는다.
    builder.stream.push_str("f*\n");
    let pad = 0.02;
    let bbox = [
        f64::from(rect.x_min) / em - pad,
        f64::from(rect.y_min) / em - pad,
        f64::from(rect.x_max) / em + pad,
        f64::from(rect.y_max) / em + pad,
    ];
    Some((FormGlyph { stream: builder.stream, bbox }, advance))
}

struct PdfOutline {
    em: f64,
    stream: String,
    cur: [f64; 2],
}

impl PdfOutline {
    fn pt(&mut self, x: f64, y: f64) {
        let _ = write!(self.stream, "{} {} ", decimal(x, 4), decimal(y, 4));
    }
}

impl OutlineBuilder for PdfOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        let (nx, ny) = (f64::from(x) / self.em, f64::from(y) / self.em);
        self.pt(nx, ny);
        self.stream.push_str("m\n");
        self.cur = [nx, ny];
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let (nx, ny) = (f64::from(x) / self.em, f64::from(y) / self.em);
        self.pt(nx, ny);
        self.stream.push_str("l\n");
        self.cur = [nx, ny];
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let [x0, y0] = self.cur;
        let (cx, cy) = (f64::from(x1) / self.em, f64::from(y1) / self.em);
        let (nx, ny) = (f64::from(x) / self.em, f64::from(y) / self.em);
        // 2차 베지어를 정확한 3차 베지어로 승격한다.
        let c1x = x0 + (2.0 / 3.0) * (cx - x0);
        let c1y = y0 + (2.0 / 3.0) * (cy - y0);
        let c2x = nx + (2.0 / 3.0) * (cx - nx);
        let c2y = ny + (2.0 / 3.0) * (cy - ny);
        self.pt(c1x, c1y);
        self.pt(c2x, c2y);
        self.pt(nx, ny);
        self.stream.push_str("c\n");
        self.cur = [nx, ny];
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (c1x, c1y) = (f64::from(x1) / self.em, f64::from(y1) / self.em);
        let (c2x, c2y) = (f64::from(x2) / self.em, f64::from(y2) / self.em);
        let (nx, ny) = (f64::from(x) / self.em, f64::from(y) / self.em);
        self.pt(c1x, c1y);
        self.pt(c2x, c2y);
        self.pt(nx, ny);
        self.stream.push_str("c\n");
        self.cur = [nx, ny];
    }

    fn close(&mut self) {
        self.stream.push_str("h\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 두 번째 호출은 같은 저장소를 돌려주고, 페이스 순서는 매번 새로 계산한 값과 같다.
    #[test]
    fn font_cache_keeps_bytes_and_face_order() {
        let first = system_font_blobs();
        assert!(std::ptr::eq(first, system_font_blobs()));
        for (bytes, faces) in first {
            assert_eq!(*faces, preferred_indices(bytes));
            assert!(faces.len() < 2 || faces[..2] == [1, 0], "컬렉션은 한국어 페이스를 먼저 본다");
        }
    }

    #[test]
    fn reused_fonts_give_identical_glyphs() {
        let prepare = || {
            let (mut bank, mut missing) = (GlyphBank::default(), 0);
            let width = bank.prepare("한글 도면 ⌀한", &mut missing).width_em;
            (bank.glyphs.iter().map(|g| g.stream.clone()).collect::<Vec<_>>(), width, missing)
        };
        assert_eq!(prepare(), prepare());
    }
}
