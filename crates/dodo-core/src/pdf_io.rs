//! 인쇄용 벡터 PDF 1.4 내보내기.
//!
//! 표시 중인 2D 도면을 A4 한 장에 맞춘다. 도형은 축척을 적용한 종이 좌표(mm)로 옮긴 뒤 pt로 쓰므로
//! 선폭·대시·치수 문자는 축척과 무관하게 종이 위의 크기를 지킨다.
//! 기본 글꼴(Helvetica WinAnsi)에 없는 한글·기호는 시스템 글꼴의 벡터 외곽선(Form XObject)으로 넣는다.

mod glyphs;

use crate::document::layers;
use crate::entity::TEXT_LINE_SPACING;
use crate::geom::{Aabb, Seg, Similarity, left, unit};
use crate::{CadError, DimensionKind, Document, Entity, EntityId, Geometry, Layer, LineType, Result, Vec2};
use glyphs::{FormGlyph, GlyphBank, PreparedText, TextPiece, win_ansi_width};
use std::collections::HashSet;
use std::f64::consts::FRAC_PI_2;
use std::fmt::Write;

/// 1mm의 pt 길이.
const PT: f64 = 72.0 / 25.4;
const A4: (f64, f64) = (297.0, 210.0);
const MARGIN: f64 = 12.0;
/// 도면틀을 뺐을 때 사방에 두는 여백(mm).
const BARE_MARGIN: f64 = 10.0;
/// 이 값 이하의 폭이나 높이는 영역으로 보지 않는다(mm).
const MIN_REGION: f64 = 1e-6;
/// 표제란의 크기와 도면명 칸·하단 칸의 폭(mm).
const TITLE: Vec2 = Vec2::new(104.0, 24.0);
const TITLE_NAME: f64 = 76.0;
const TITLE_CELL: f64 = 26.0;
const TITLE_PADDING: f64 = 2.0;
const FRAME_WIDTH: f64 = 0.35;
const THIN_WIDTH: f64 = 0.18;
const OUTLINE_WIDTH: f64 = 0.25;
const INK: [u8; 3] = [0x17, 0x23, 0x33];

const ARROW_LENGTH: f64 = 2.5;
const ARROW_HALF_WIDTH: f64 = 0.5;
/// 화살표를 바깥으로 돌렸을 때 치수선을 연장하는 길이.
const ARROW_TAIL: f64 = 5.0;
const LABEL_SIZE: f64 = 9.0 / PT;
const LABEL_GAP: f64 = 1.5;
/// 치수 문자 하나의 최대 폭. 양쪽 끝에 하나씩 놓여도 작도 영역의 짧은 변(150mm) 안에 들어간다.
const LABEL_MAX_WIDTH: f64 = 60.0;

/// Helvetica의 대문자 높이와 글꼴 상자의 위아래 한계(em).
const CAP_HEIGHT: f64 = 0.718;
const ASCENT: f64 = 0.931;
const DESCENT: f64 = 0.225;

/// 기본 레이어 8색의 화면 색과 백지용 잉크.
const PRINT_COLORS: [(u32, u32); 8] = [
    (0xDCEAFA, 0x172333),
    (0x71CEFF, 0x14547A),
    (0xF1B971, 0x834608),
    (0x50E4CF, 0x006355),
    (0xACBBD0, 0x495563),
    (0xC19AFF, 0x563889),
    (0xEB96CF, 0x802755),
    (0xFFF28C, 0x654D00),
];
/// 백지에서 읽을 수 있는 가장 밝은 잉크의 밝기(0–255).
const MAX_LUMA: f64 = 100.0;

/// CP1252의 0x80–0x9F. 비어 있는 자리는 `\0`이다.
const CP1252_HIGH: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘', '’', '“', '”', '•',
    '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

/// Helvetica의 WinAnsi 0x20–0xFF 글자 폭(1/1000 em).
#[rustfmt::skip]
const WIDTHS: [u16; 224] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, 350,
    556, 350, 222, 556, 333, 1000, 556, 556, 333, 1000, 667, 333, 1000, 350, 611, 350,
    350, 222, 222, 333, 333, 350, 556, 1000, 333, 1000, 500, 333, 944, 350, 500, 667,
    278, 333, 556, 556, 556, 556, 260, 556, 333, 737, 370, 556, 584, 333, 737, 333,
    400, 584, 333, 333, 333, 556, 537, 278, 333, 333, 365, 556, 834, 834, 834, 611,
    667, 667, 667, 667, 667, 667, 1000, 722, 667, 667, 667, 667, 278, 278, 278, 278,
    722, 722, 778, 778, 778, 778, 778, 584, 778, 722, 722, 722, 722, 667, 667, 611,
    556, 556, 556, 556, 556, 556, 889, 500, 556, 556, 556, 556, 278, 278, 278, 278,
    556, 556, 556, 556, 556, 556, 556, 584, 611, 556, 556, 556, 556, 500, 556, 500,
];

/// 내보낼 범위. 어느 범위든 표시 중인 레이어만 쓴다.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum PdfScope {
    #[default]
    All,
    /// 월드 좌표(mm) 사각형의 안쪽만 잘라 낸다.
    Region(Aabb),
    /// 고른 객체 전체.
    Selection(Vec<EntityId>),
}

/// A4 용지 방향. 자동은 출력 범위의 폭이 높이보다 크면 가로다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PdfOrientation {
    #[default]
    Auto,
    Landscape,
    Portrait,
}

impl PdfOrientation {
    /// `size`는 자동일 때 방향을 정하는 출력 범위의 크기다.
    fn page(self, size: Vec2) -> Vec2 {
        let landscape = match self {
            Self::Auto => size.x > size.y + 1e-6,
            Self::Landscape => true,
            Self::Portrait => false,
        };
        if landscape { Vec2::new(A4.0, A4.1) } else { Vec2::new(A4.1, A4.0) }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfOptions {
    /// 표제란의 도면명. 없으면 문서 이름을 쓴다.
    pub title: Option<String>,
    pub scope: PdfScope,
    pub orientation: PdfOrientation,
    /// 도면틀과 표제란을 넣는다.
    pub show_frame: bool,
    /// 모든 선과 문자를 한 가지 잉크로 찍는다.
    pub monochrome: bool,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            title: None,
            scope: PdfScope::All,
            orientation: PdfOrientation::Auto,
            show_frame: true,
            monochrome: false,
        }
    }
}

/// 표시 중인 도면을 A4 한 장의 PDF로 내보낸다. 두 번째 값은 형식상 잃는 정보의 목록이다.
pub fn export(doc: &Document) -> Result<(Vec<u8>, Vec<String>)> {
    export_with_options(doc, &PdfOptions::default())
}

/// 표제란의 도면명을 바꿔 PDF 바이트만 얻는다. 내보낼 수 없는 도면이면 빈 배열이다.
///
/// 오류와 경고가 필요하면 [`export`]를 쓴다.
pub fn export_pdf(doc: &Document, title: &str) -> Vec<u8> {
    let options = PdfOptions { title: Some(title.into()), ..PdfOptions::default() };
    export_with_options(doc, &options).map(|(bytes, _)| bytes).unwrap_or_default()
}

/// 범위·방향·도면틀·색을 골라 A4 한 장의 PDF로 내보낸다. 잘못된 범위는 전체 도면으로 대신하지 않고 오류로 알린다.
pub fn export_with_options(doc: &Document, options: &PdfOptions) -> Result<(Vec<u8>, Vec<String>)> {
    let items = collect(doc, options)?;
    let mut bank = GlyphBank::default();
    let layout = match options.scope {
        PdfScope::Region(region) => Layout::region(&items, region, options, &mut bank),
        PdfScope::All | PdfScope::Selection(_) => Layout::fit(&items, options, &mut bank)?,
    };
    let Layout { page, sheet, shift, clip } = layout;

    let mut missing = sheet.missing;
    let mut out = Content::for_objects(sheet.items.len());
    if let Some(clip) = clip {
        out.begin_clip(clip);
    }
    for (pen, marks) in &sheet.items {
        out.entity(pen, marks, shift);
    }
    if clip.is_some() {
        out.op("Q");
    }
    if options.show_frame {
        let title = options.title.as_deref().unwrap_or(&doc.name);
        let layer_count = doc.layers().iter().filter(|l| l.visible).count();
        out.frame(page, title, sheet.scale, layer_count, items.len(), &mut bank, &mut missing);
    }
    if out.invalid {
        return Err(CadError::geometry("유효하지 않은 좌표가 있어 PDF로 내보낼 수 없습니다"));
    }
    let warnings = match missing {
        0 => vec![],
        n => vec![format!("PDF 글꼴에서 찾을 수 없는 문자 {n}개를 ?로 바꿨습니다")],
    };
    Ok((file(page, out.text.as_bytes(), &bank.glyphs), warnings))
}

/// 범위에 드는 표시 객체와 펜을 문서 순서대로 모은다.
fn collect<'a>(doc: &'a Document, options: &PdfOptions) -> Result<Vec<(&'a Entity, Pen)>> {
    let shown = |e: &'a Entity| doc.layer(e.layer).filter(|l| l.visible).map(|l| (e, l));
    let pen = |(e, l): (&'a Entity, &Layer)| (e, Pen::of(e, l, options.monochrome));
    match &options.scope {
        PdfScope::All => Ok(doc.entities().filter_map(shown).map(pen).collect()),
        PdfScope::Region(region) => {
            validate_region(*region)?;
            // 공간 인덱스의 경계는 호의 중심까지 품어 실제보다 넓으므로 정확한 경계로 한 번 더 거른다.
            let near = doc.query(*region).into_iter().filter(|e| e.geometry.bbox().intersects(*region));
            Ok(near.filter_map(shown).map(pen).collect())
        }
        PdfScope::Selection(ids) => {
            let ids: HashSet<EntityId> = ids.iter().copied().collect();
            let items: Vec<_> = doc.entities().filter(|e| ids.contains(&e.id)).filter_map(shown).map(pen).collect();
            if items.is_empty() {
                return Err(CadError::NotFound("내보낼 객체를 먼저 선택하세요".into()));
            }
            Ok(items)
        }
    }
}

fn validate_region(region: Aabb) -> Result<()> {
    let (size, center) = (region.size(), region.center());
    if ![region.min, region.max, size, center].iter().all(|v| v.is_finite()) {
        return Err(CadError::geometry("PDF 영역의 좌표가 올바르지 않습니다"));
    }
    if !size.cmpgt(Vec2::splat(MIN_REGION)).all() {
        return Err(CadError::geometry("영역이 너무 작습니다. 더 넓게 지정하세요"));
    }
    Ok(())
}

/// 도면·주석이 들어갈 수 있는 종이 영역. 도면틀이 있으면 표제란 위로 6mm를 띄운다.
fn area(page: Vec2, show_frame: bool) -> Aabb {
    if show_frame {
        Aabb { min: Vec2::new(18.0, 42.0), max: page - Vec2::splat(18.0) }
    } else {
        Aabb { min: Vec2::splat(BARE_MARGIN), max: page - Vec2::splat(BARE_MARGIN) }
    }
}

/// 용지 위에 자리를 잡은 도면.
struct Layout {
    page: Vec2,
    sheet: Sheet,
    /// [`Sheet`]의 좌표를 용지 위치로 옮기는 거리.
    shift: Vec2,
    /// 본문을 가둘 종이 사각형(mm).
    clip: Option<Aabb>,
}

impl Layout {
    /// 주석과 선폭까지 모두 들어가게 맞추고 잉크를 가운데에 놓는다.
    fn fit(items: &[(&Entity, Pen)], options: &PdfOptions, bank: &mut GlyphBank) -> Result<Self> {
        let (page, sheet) = fit(items, options, bank)?;
        let center = area(page, options.show_frame).center();
        let shift = if sheet.ink.is_empty() { Vec2::ZERO } else { center - sheet.ink.center() };
        Ok(Self { page, sheet, shift, clip: None })
    }

    /// 영역이 작도 영역을 채우도록 확대·축소하고 가운데를 맞춘다. 종횡비 차이로 남는 자리는 비워 둔다.
    fn region(items: &[(&Entity, Pen)], region: Aabb, options: &PdfOptions, bank: &mut GlyphBank) -> Self {
        let page = options.orientation.page(region.size());
        let area = area(page, options.show_frame);
        let scale = (region.size() / area.size()).max_element().clamp(1e-4, 1e9);
        let sheet = Sheet::new(items, region.center(), scale, bank);
        let half = region.size() * 0.5 / scale;
        let clip = Aabb { min: (area.center() - half).max(area.min), max: (area.center() + half).min(area.max) };
        Self { page, sheet, shift: area.center(), clip: Some(clip) }
    }
}

/// 용지 방향과 축척을 정한다. 종이 크기가 고정된 주석과 선폭까지 작도 영역에 들어가야 한다.
fn fit(items: &[(&Entity, Pen)], options: &PdfOptions, bank: &mut GlyphBank) -> Result<(Vec2, Sheet)> {
    let bounds = items.iter().fold(Aabb::EMPTY, |b, (e, _)| b.union(e.geometry.bbox()));
    let center = if bounds.is_empty() { Vec2::ZERO } else { bounds.center() };
    let actual = Sheet::new(items, center, 1.0, bank);
    let page = options.orientation.page(actual.ink_size());
    let room = area(page, options.show_frame).size();

    let model = actual.model_size();
    let mut sheet = actual;
    let mut scale = ceil_scale((model / room).max_element());
    for round in 0..64 {
        if !scale.is_finite() {
            break;
        }
        if scale != sheet.scale {
            sheet = Sheet::new(items, center, scale, bank);
        }
        if sheet.ink_size().cmple(room + Vec2::splat(1e-6)).all() {
            return Ok((page, sheet));
        }
        // 축척으로 줄지 않는 몫을 빼고 남은 자리에 도형을 맞춘다.
        let fixed = sheet.ink_size() - sheet.model_size();
        let left_over = (room - fixed).max(room * 0.02);
        let step = if round < 16 { scale + 1e-3 } else { scale * 1.5 };
        scale = ceil_scale((model / left_over).max_element()).max(ceil_scale(step));
    }
    Err(CadError::geometry("도면을 용지에 맞출 수 없습니다"))
}

/// 1 이상으로 소수 셋째 자리까지 올린 축척.
fn ceil_scale(x: f64) -> f64 {
    ((x * 1000.0 - 1e-6).ceil() / 1000.0).max(1.0)
}

/// 표제란의 축척 표기. 확대 출력은 `2:1`처럼 적는다.
fn scale_label(scale: f64) -> String {
    if scale >= 1.0 { format!("1:{}", decimal(scale, 3)) } else { format!("{}:1", decimal(1.0 / scale, 3)) }
}

fn rgb(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

/// 어두운 화면용 색을 백지에서 읽히는 잉크로 바꾼다.
fn print_color(c: [u8; 3]) -> [u8; 3] {
    if let Some((_, ink)) = PRINT_COLORS.iter().find(|(screen, _)| rgb(*screen) == c) {
        return rgb(*ink);
    }
    let [r, g, b] = c.map(f64::from);
    let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if luma > MAX_LUMA { c.map(|v| (f64::from(v) * MAX_LUMA / luma).round() as u8) } else { c }
}

struct Pen {
    color: [u8; 3],
    width: f64,
    line_type: LineType,
}

impl Pen {
    fn of(e: &Entity, layer: &Layer, monochrome: bool) -> Self {
        let outline = layer.id == layers::OUTLINE && !e.construction && !e.geometry.is_annotation();
        Self {
            color: if monochrome { INK } else { print_color(layer.color) },
            width: if outline { OUTLINE_WIDTH } else { THIN_WIDTH },
            line_type: layer.line_type,
        }
    }
}

/// 종이 좌표(mm)에 놓인 표시 하나.
enum Mark {
    Path { segs: Vec<Seg>, closed: bool },
    Arrow([Vec2; 3]),
    Text(TextRun),
}

struct TextRun {
    origin: Vec2,
    dir: Vec2,
    /// 글꼴 크기(mm).
    size: f64,
    prepared: PreparedText,
}

impl TextRun {
    fn corners(&self) -> [Vec2; 4] {
        let along = self.dir * self.prepared.width_em * self.size;
        let up = left(self.dir) * self.size;
        let (low, high) = (self.origin - up * DESCENT, self.origin + up * ASCENT);
        [low, low + along, high + along, high]
    }
}

/// 한 축척으로 배치한 도면. 아직 용지 위치로 옮기지 않은 종이 mm 좌표다.
struct Sheet {
    scale: f64,
    items: Vec<(Pen, Vec<Mark>)>,
    /// 축척을 따라 줄어드는 형상의 범위.
    model: Aabb,
    /// 선폭과 고정 크기 주석까지 포함한 범위.
    ink: Aabb,
    missing: usize,
}

impl Sheet {
    fn new(items: &[(&Entity, Pen)], center: Vec2, scale: f64, bank: &mut GlyphBank) -> Self {
        let to_paper = Similarity { x_axis: Vec2::X / scale, y_axis: Vec2::Y / scale, offset: -center / scale };
        let mut sheet = Self { scale, items: vec![], model: Aabb::EMPTY, ink: Aabb::EMPTY, missing: 0 };
        for (e, pen) in items {
            let mut b = Builder { sheet: &mut sheet, bank, to_paper, half_width: pen.width * 0.5, marks: vec![] };
            b.geometry(&e.geometry);
            let marks = b.marks;
            sheet.items.push((Pen { ..*pen }, marks));
        }
        sheet
    }
    fn ink_size(&self) -> Vec2 {
        if self.ink.is_empty() { Vec2::ZERO } else { self.ink.size() }
    }
    fn model_size(&self) -> Vec2 {
        if self.model.is_empty() { Vec2::ZERO } else { self.model.size() }
    }
}

struct Builder<'a> {
    sheet: &'a mut Sheet,
    bank: &'a mut GlyphBank,
    to_paper: Similarity,
    half_width: f64,
    marks: Vec<Mark>,
}

impl Builder<'_> {
    fn path(&mut self, segs: Vec<Seg>, closed: bool) {
        let b = segs.iter().fold(Aabb::EMPTY, |b, s| b.union(s.bbox()));
        self.sheet.ink = self.sheet.ink.union(b.inflate(self.half_width));
        self.marks.push(Mark::Path { segs, closed });
    }
    /// 축척을 따르는 경로.
    fn model_path(&mut self, segs: Vec<Seg>, closed: bool) {
        self.sheet.model = segs.iter().fold(self.sheet.model, |b, s| b.union(s.bbox()));
        self.path(segs, closed);
    }
    fn text(&mut self, run: TextRun) -> Aabb {
        let b = Aabb::from_points(run.corners());
        self.sheet.ink = self.sheet.ink.union(b);
        self.marks.push(Mark::Text(run));
        b
    }
    fn arrow(&mut self, tip: Vec2, dir: Vec2) {
        let (back, side) = (tip - dir * ARROW_LENGTH, left(dir) * ARROW_HALF_WIDTH);
        let triangle = [tip, back + side, back - side];
        self.sheet.ink = self.sheet.ink.union(Aabb::from_points(triangle));
        self.marks.push(Mark::Arrow(triangle));
    }
    /// `tip`에서 바깥(`out`)을 가리키는 화살표. 자리가 좁으면 연장선과 함께 바깥에서 안쪽을 가리킨다.
    fn end_arrow(&mut self, tip: Vec2, out: Vec2, narrow: bool) {
        if narrow {
            self.path(vec![Seg::line(tip, tip + out * ARROW_TAIL)], false);
            self.arrow(tip, -out);
        } else {
            self.arrow(tip, out);
        }
    }

    fn geometry(&mut self, g: &Geometry) {
        match g {
            Geometry::Text { position, height, rotation, content } => {
                let dir = unit(*rotation);
                let height = height * self.to_paper.factor();
                let origin = self.to_paper.point(*position);
                let content = content.replace("\r\n", "\n").replace('\r', "\n");
                for (i, line) in content.split('\n').enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    let run = TextRun {
                        origin: origin - left(dir) * height * TEXT_LINE_SPACING * i as f64,
                        dir,
                        size: height / CAP_HEIGHT,
                        prepared: self.bank.prepare(line, &mut self.sheet.missing),
                    };
                    let b = self.text(run);
                    self.sheet.model = self.sheet.model.union(b);
                }
            }
            Geometry::Dimension { dimension, .. } => {
                self.dimension(g, dimension, &g.dimension_label().unwrap_or_default())
            }
            _ => {
                let segs = self.paper_segments(g);
                self.model_path(segs, g.is_closed());
            }
        }
    }

    fn paper_segments(&self, g: &Geometry) -> Vec<Seg> {
        g.segments().iter().map(|s| s.transform(&self.to_paper)).collect()
    }

    fn dimension(&mut self, g: &Geometry, d: &DimensionKind, label: &str) {
        for s in self.paper_segments(g) {
            // 오프셋이 0이면 보조선이 없다.
            if s.length() > 0.0 {
                self.model_path(vec![s], false);
            }
        }
        let label = Label::new(label, self.bank, &mut self.sheet.missing);
        let at = |p: Vec2| self.to_paper.point(p);
        match *d {
            DimensionKind::Linear { a, b, offset } => {
                let dir = (b - a).normalize_or_zero();
                let out = if offset < 0.0 { -left(dir) } else { left(dir) };
                let shift = left(dir) * offset;
                let (p, q) = (at(a + shift), at(b + shift));
                let narrow = p.distance(q) < 2.0 * ARROW_LENGTH + 1.0;
                self.end_arrow(p, -dir, narrow);
                self.end_arrow(q, dir, narrow);
                self.label(label, p.midpoint(q) + out * (LABEL_GAP + label_height() * 0.5), dir);
            }
            DimensionKind::Radius { center, edge } => {
                let (c, e) = (at(center), at(edge));
                let dir = (edge - center).normalize_or_zero();
                self.end_arrow(e, dir, c.distance(e) < ARROW_LENGTH + 1.0);
                let up = left(readable(dir));
                self.label(label, c.midpoint(e) + up * (LABEL_GAP + label_height() * 0.5), dir);
            }
            DimensionKind::Angular { vertex, radius, start, sweep } => {
                let (v, r) = (at(vertex), radius * self.to_paper.factor());
                let (from, to) = (unit(start), unit(start + sweep));
                let narrow = r * sweep < 2.0 * ARROW_LENGTH + 1.0;
                for side in [from, to] {
                    self.model_path(vec![Seg::line(v, v + side * r)], false);
                }
                self.end_arrow(v + from * r, -left(from), narrow);
                self.end_arrow(v + to * r, left(to), narrow);
                let out = unit(start + sweep * 0.5);
                // 가로로 놓은 글자 상자가 호에서 떨어지도록 방향별 반폭을 더한다.
                let half = Vec2::new(label.width, label_height()) * 0.5;
                self.label(label, v + out * (r + LABEL_GAP + out.abs().dot(half)), Vec2::X);
            }
            DimensionKind::Leader { tip, elbow } => {
                let (t, e) = (at(tip), at(elbow));
                self.arrow(t, (tip - elbow).normalize_or_zero());
                if label.width > 0.0 {
                    let side = if elbow.x < tip.x { -Vec2::X } else { Vec2::X };
                    let end = e + side * label.width;
                    self.path(vec![Seg::line(e, end)], false);
                    let above = Vec2::Y * (LABEL_GAP + label_height() * 0.5);
                    self.label(label, e.midpoint(end) + above, Vec2::X);
                }
            }
        }
    }

    /// 대문자 높이의 가운데를 `center`에 맞춘 치수 문자.
    fn label(&mut self, label: Label, center: Vec2, dir: Vec2) {
        if label.prepared.is_empty() {
            return;
        }
        let dir = readable(dir);
        let origin = center - dir * label.width * 0.5 - left(dir) * label.size * CAP_HEIGHT * 0.5;
        self.text(TextRun { origin, dir, size: label.size, prepared: label.prepared });
    }
}

struct Label {
    prepared: PreparedText,
    size: f64,
    width: f64,
}

impl Label {
    fn new(text: &str, bank: &mut GlyphBank, missing: &mut usize) -> Self {
        let prepared = bank.prepare(text, missing);
        let (size, width) = shrink_em(prepared.width_em, LABEL_SIZE, LABEL_MAX_WIDTH);
        Self { prepared, size, width }
    }
}

fn label_height() -> f64 {
    LABEL_SIZE * CAP_HEIGHT
}

/// 왼쪽→오른쪽 또는 아래→위로 읽히는 방향.
fn readable(dir: Vec2) -> Vec2 {
    if dir.x < -1e-6 || (dir.x.abs() <= 1e-6 && dir.y < 0.0) { -dir } else { dir }
}

/// 유니코드를 WinAnsi(CP1252) 바이트로 바꾼다. 표현할 수 없는 문자는 `?`로 대신하고 개수를 센다.
#[cfg(test)]
fn encode(text: &str, missing: &mut usize) -> Vec<u8> {
    text.chars()
        .map(|c| match c {
            ' '..='~' | '\u{A0}'..='\u{FF}' => c as u8,
            _ if c.is_control() => b' ',
            _ => match CP1252_HIGH.iter().position(|&h| h == c) {
                Some(i) => 0x80 + i as u8,
                None => {
                    *missing += 1;
                    b'?'
                }
            },
        })
        .collect()
}

/// `max` 폭에 들어가도록 줄인 글꼴 크기와 그때의 폭.
fn shrink_em(em: f64, size: f64, max: f64) -> (f64, f64) {
    let size = if em * size > max { max / em } else { size };
    (size, em * size)
}

/// 불필요한 0을 뺀 고정 소수점 표기.
fn decimal(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { s.into() }
}

/// 페이지 콘텐츠 스트림. 받는 좌표와 길이는 모두 종이 mm다.
struct Content {
    text: String,
    invalid: bool,
}

impl Content {
    /// 객체 하나가 차지하는 평균 길이와, 객체가 아주 많을 때도 미리 잡는 상한(바이트).
    const BYTES_PER_OBJECT: usize = 192;
    const MAX_RESERVE: usize = 4 * 1024 * 1024;

    /// 객체 수에 비례해 버퍼를 미리 잡는다. 상한을 넘는 몫은 쓰면서 늘린다.
    fn for_objects(count: usize) -> Self {
        // 도면틀과 표제란의 몫을 더한다.
        let bytes = count.saturating_mul(Self::BYTES_PER_OBJECT).saturating_add(2048).min(Self::MAX_RESERVE);
        Self { text: String::with_capacity(bytes), invalid: false }
    }
    fn number(&mut self, v: f64, digits: usize) {
        self.invalid |= !v.is_finite();
        self.text.push_str(&decimal(v, digits));
        self.text.push(' ');
    }
    fn point(&mut self, p: Vec2) {
        self.number(p.x * PT, 3);
        self.number(p.y * PT, 3);
    }
    fn op(&mut self, op: &str) {
        self.text.push_str(op);
        self.text.push('\n');
    }
    fn width(&mut self, mm: f64) {
        self.number(mm * PT, 4);
        self.op("w");
    }
    fn color(&mut self, c: [u8; 3]) {
        for op in ["RG", "rg"] {
            for v in c {
                self.number(f64::from(v) / 255.0, 4);
            }
            self.op(op);
        }
    }

    /// 그래픽 상태를 저장하고 이후의 그리기를 사각형 안에 가둔다. `Q`로 푼다.
    fn begin_clip(&mut self, clip: Aabb) {
        self.op("q");
        self.point(clip.min);
        // 아주 가는 영역도 반올림으로 폭이 0이 되지 않게 한다.
        for v in (clip.size() * PT).max(Vec2::splat(1e-3)).to_array() {
            self.number(v, 3);
        }
        self.op("re W n");
    }

    fn entity(&mut self, pen: &Pen, marks: &[Mark], shift: Vec2) {
        let dash = match pen.line_type {
            LineType::Continuous => "[] 0 d",
            LineType::Center => "[6 3 1.5 3] 0 d",
            LineType::Hidden => "[4 3] 0 d",
        };
        self.op("q");
        self.color(pen.color);
        self.width(pen.width);
        // 둥근 이음은 뾰족한 모서리가 선폭 밖으로 튀어나가지 않게 한다.
        self.op("1 j");
        self.op(dash);
        for m in marks {
            match m {
                Mark::Path { segs, closed } => self.path(segs, *closed, shift),
                Mark::Arrow(points) => {
                    self.op("q");
                    self.op("[] 0 d");
                    for (p, op) in points.iter().zip(["m", "l", "l"]) {
                        self.point(*p + shift);
                        self.op(op);
                    }
                    self.op("h f");
                    self.op("Q");
                }
                Mark::Text(t) => self.run(t, shift),
            }
        }
        self.op("Q");
    }

    fn path(&mut self, segs: &[Seg], closed: bool, shift: Vec2) {
        let Some(first) = segs.first() else { return };
        self.point(first.start() + shift);
        self.op("m");
        for (i, s) in segs.iter().enumerate() {
            match *s {
                // 닫힌 경로의 마지막 직선은 `h`가 긋는다.
                Seg::Line { .. } if closed && i + 1 == segs.len() => {}
                Seg::Line { b, .. } => {
                    self.point(b + shift);
                    self.op("l");
                }
                Seg::Arc { center, radius, start, sweep } => self.arc(center + shift, radius, start, sweep),
            }
        }
        self.op(if closed { "h S" } else { "S" });
    }

    /// 현재 점에서 이어지는 호를 90° 이하의 3차 베지어로 나눠 쓴다.
    fn arc(&mut self, center: Vec2, radius: f64, start: f64, sweep: f64) {
        let n = (sweep.abs() / FRAC_PI_2 - 1e-9).ceil().max(0.0) as usize;
        if sweep == 0.0 || n == 0 {
            return;
        }
        let step = sweep / n as f64;
        let handle = 4.0 * radius / 3.0 * (step / 4.0).tan();
        for i in 0..n {
            let (u, v) = (unit(start + step * i as f64), unit(start + step * (i + 1) as f64));
            let (p, q) = (center + u * radius, center + v * radius);
            self.point(p + left(u) * handle);
            self.point(q - left(v) * handle);
            self.point(q);
            self.op("c");
        }
    }

    fn run(&mut self, t: &TextRun, shift: Vec2) {
        // 아주 작은 축척에서도 글꼴 크기가 0이 되지 않게 한다.
        let sz_pt = (t.size * PT).max(1e-4);
        let mut cursor = t.origin + shift;
        for piece in &t.prepared.pieces {
            match piece {
                TextPiece::WinAnsi(bytes) => {
                    self.text.push_str("BT /F1 ");
                    self.number(sz_pt, 4);
                    self.text.push_str("Tf ");
                    for v in [t.dir.x, t.dir.y, -t.dir.y, t.dir.x] {
                        self.number(v, 6);
                    }
                    self.point(cursor);
                    self.text.push_str("Tm <");
                    for b in bytes {
                        let _ = write!(self.text, "{b:02X}");
                    }
                    self.op("> Tj ET");
                    cursor += t.dir * win_ansi_width(bytes) * t.size;
                }
                TextPiece::Outline { xobj, advance } => {
                    if let Some(id) = xobj {
                        self.op("q");
                        for v in [t.dir.x * sz_pt, t.dir.y * sz_pt, -t.dir.y * sz_pt, t.dir.x * sz_pt] {
                            self.number(v, 5);
                        }
                        self.point(cursor);
                        let _ = writeln!(self.text, "cm /G{id} Do");
                        self.op("Q");
                    }
                    cursor += t.dir * (*advance * t.size);
                }
            }
        }
    }

    /// 외곽 도면틀과 우하단 표제란.
    #[allow(clippy::too_many_arguments)]
    fn frame(
        &mut self,
        page: Vec2,
        title: &str,
        scale: f64,
        layers: usize,
        entities: usize,
        bank: &mut GlyphBank,
        missing: &mut usize,
    ) {
        let (min, max) = (Vec2::splat(MARGIN), page - Vec2::splat(MARGIN));
        let corner = Vec2::new(max.x - TITLE.x, min.y);
        let (middle, top) = (corner.y + TITLE.y * 0.5, corner.y + TITLE.y);
        self.op("q");
        self.color(INK);
        self.op("[] 0 d");
        self.width(FRAME_WIDTH);
        self.path(&Aabb { min, max }.edges(), true, Vec2::ZERO);
        let left_top = Vec2::new(corner.x, top);
        self.path(&[Seg::line(corner, left_top), Seg::line(left_top, Vec2::new(max.x, top))], false, Vec2::ZERO);
        self.width(THIN_WIDTH);
        let name_end = corner.x + TITLE_NAME;
        let mut inner = vec![
            (Vec2::new(corner.x, middle), Vec2::new(max.x, middle)),
            (Vec2::new(name_end, middle), Vec2::new(name_end, top)),
        ];
        inner.extend((1..4).map(|i| {
            let x = corner.x + TITLE_CELL * f64::from(i);
            (Vec2::new(x, corner.y), Vec2::new(x, middle))
        }));
        for (a, b) in inner {
            self.path(&[Seg::line(a, b)], false, Vec2::ZERO);
        }

        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        let (large, small) = (10.0 / PT, 8.0 / PT);
        let name = bank.ellipsize(
            if title.is_empty() { "Untitled" } else { &title },
            (TITLE_NAME - 2.0 * TITLE_PADDING) / large,
            missing,
        );
        self.cell(Vec2::new(corner.x, middle), TITLE_NAME, large, name);
        let brand = bank.prepare("dodoCAD", missing);
        self.cell(Vec2::new(name_end, middle), TITLE.x - TITLE_NAME, large, brand);
        let scale = scale_label(scale);
        for (i, s) in
            [scale, "mm".into(), format!("Layers {layers}"), format!("Entities {entities}")].into_iter().enumerate()
        {
            let at = corner + Vec2::X * TITLE_CELL * i as f64;
            let prepared = bank.prepare(&s, missing);
            self.cell(at, TITLE_CELL, small, prepared);
        }
        self.op("Q");
    }

    /// 좌하단이 `corner`인 표제란 한 칸의 글자. 칸보다 길면 글자를 줄인다.
    fn cell(&mut self, corner: Vec2, width: f64, size: f64, prepared: PreparedText) {
        let (size, _) = shrink_em(prepared.width_em, size, width - 2.0 * TITLE_PADDING);
        let baseline = (TITLE.y * 0.5 - size * CAP_HEIGHT) * 0.5;
        let origin = corner + Vec2::new(TITLE_PADDING, baseline);
        self.run(&TextRun { origin, dir: Vec2::X, size, prepared }, Vec2::ZERO);
    }
}

/// 페이지 콘텐츠 스트림과 중복 제거된 벡터 글리프 Form XObject들로 이뤄진 한 페이지 PDF.
fn file(page: Vec2, content: &[u8], glyphs: &[FormGlyph]) -> Vec<u8> {
    let (w, h) = (decimal(page.x * PT, 3), decimal(page.y * PT, 3));
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend(content);
    stream.extend(b"\nendstream");
    let resources = if glyphs.is_empty() {
        "<< /Font << /F1 5 0 R >> >>".to_string()
    } else {
        let mut xobjs = String::new();
        for i in 0..glyphs.len() {
            let _ = write!(xobjs, "/G{i} {} 0 R ", 6 + i);
        }
        format!("<< /Font << /F1 5 0 R >> /XObject << {xobjs}>> >>")
    };
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources {resources} /Contents 4 0 R >>")
            .into_bytes(),
        stream,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
    ];
    for g in glyphs {
        let body = g.stream.as_bytes();
        let bbox = g.bbox.map(|v| decimal(v, 4)).join(" ");
        let mut obj = format!(
            "<< /Type /XObject /Subtype /Form /BBox [{bbox}] /Resources << >> /Length {} >>\nstream\n",
            body.len()
        )
        .into_bytes();
        obj.extend(body);
        obj.extend(b"\nendstream");
        objects.push(obj);
    }
    // 두 번째 줄은 전송 프로그램이 이진 파일로 다루게 하는 주석이다.
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut xref = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, body) in objects.iter().enumerate() {
        let _ = writeln!(xref, "{:010} 00000 n ", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    out.extend(xref.bytes());
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_colors_and_threshold() {
        for (screen, ink) in PRINT_COLORS {
            assert_eq!(print_color(rgb(screen)), rgb(ink));
        }
        // 밝기 100까지는 그대로, 101부터 100으로 낮춘다.
        assert_eq!(print_color([100, 100, 100]), [100, 100, 100]);
        assert_eq!(print_color([101, 101, 101]), [100, 100, 100]);
        assert_eq!(print_color([255, 255, 255]), [100, 100, 100]);
        assert_eq!(print_color([0, 0, 255]), [0, 0, 255]);
    }

    #[test]
    fn win_ansi_encoding() {
        let mut missing = 0;
        assert_eq!(encode("Ø°±× €Ÿ(\\)", &mut missing), b"\xD8\xB0\xB1\xD7 \x80\x9F(\\)");
        assert_eq!(missing, 0);
        assert_eq!(encode("가\tA\u{81}", &mut missing), b"? A ");
        assert_eq!(missing, 1);
    }

    #[test]
    fn numbers_are_plain_decimals() {
        for (v, s) in [(1.0, "1"), (-0.00001, "0"), (100.0, "100"), (2.5, "2.5"), (1e9, "1000000000")] {
            assert_eq!(decimal(v, 3), s);
        }
        assert_eq!((ceil_scale(0.2), ceil_scale(2.0), ceil_scale(2.0001)), (1.0, 2.0, 2.001));
    }

    #[test]
    fn scale_label_covers_both_directions() {
        for (scale, label) in
            [(1.0, "1:1"), (3.836, "1:3.836"), (0.5, "2:1"), (120.0 / 277.0, "2.308:1"), (1e9, "1:1000000000")]
        {
            assert_eq!(scale_label(scale), label);
        }
    }

    #[test]
    fn drawing_area_depends_on_the_frame() {
        let page = PdfOrientation::Landscape.page(Vec2::ZERO);
        assert_eq!(area(page, true), Aabb { min: Vec2::new(18.0, 42.0), max: Vec2::new(279.0, 192.0) });
        assert_eq!(area(page, false).size(), Vec2::new(277.0, 190.0));
    }

    /// 선·치수·한글 어느 것이든 흑백이면 한 잉크다.
    #[test]
    fn monochrome_pens_are_all_ink() {
        let doc = crate::sample::bracket();
        let options = PdfOptions { monochrome: true, ..PdfOptions::default() };
        let items = collect(&doc, &options).unwrap();
        assert!(!items.is_empty() && items.iter().all(|(_, pen)| pen.color == INK));
        let color = collect(&doc, &PdfOptions::default()).unwrap();
        assert!(color.iter().any(|(_, pen)| pen.color != INK));
        for ((_, a), (_, b)) in items.iter().zip(&color) {
            assert!(a.width == b.width && a.line_type == b.line_type, "선폭과 선종류는 그대로다");
        }
    }

    #[test]
    fn content_reserve_scales_and_is_bounded() {
        let reserve = |n| Content::for_objects(n).text.capacity();
        assert!(reserve(0) > 0 && reserve(1000) >= 1000 * Content::BYTES_PER_OBJECT);
        assert!(reserve(usize::MAX) <= Content::MAX_RESERVE + 64, "오버플로와 과대 할당이 없다");
    }

    #[test]
    fn long_title_is_ellipsized_by_width() {
        let mut bank = GlyphBank::default();
        let mut missing = 0;
        let long = "W".repeat(80);
        let name = bank.ellipsize(&long, 20.0, &mut missing);
        assert!(name.width_em <= 20.0 && name.width_em > 18.5);
        let short = bank.ellipsize("Bracket_01", 20.0, &mut missing);
        assert!((short.width_em - win_ansi_width(b"Bracket_01")).abs() < 1e-12);
    }

    /// 어떤 축척에서도 실제 잉크가 작도 영역을 벗어나지 않는다.
    #[test]
    fn ink_stays_inside_drawing_area() {
        let dim = |dimension, text: Option<&str>| Geometry::Dimension { dimension, text: text.map(Into::into) };
        let long = "M".repeat(200);
        for size in [0.5, 5.0, 150.0, 261.0, 4000.0, 1e8] {
            let (a, b) = (Vec2::new(-size, 0.0), Vec2::new(size, size * 0.3));
            let mut doc = Document::new("t");
            for g in [
                Geometry::Line { a, b },
                dim(DimensionKind::Leader { tip: a, elbow: a - Vec2::X * size * 0.1 }, Some(&long)),
                dim(DimensionKind::Leader { tip: b, elbow: b + Vec2::X * size * 0.1 }, Some(&long)),
                dim(DimensionKind::Linear { a, b, offset: size * 0.1 }, None),
                dim(DimensionKind::Radius { center: a, edge: b }, None),
                dim(DimensionKind::Angular { vertex: a, radius: size * 0.2, start: 1.0, sweep: 4.0 }, None),
            ] {
                g.validate().unwrap();
                doc.add_unlogged(layers::OUTLINE, g, false);
            }
            let items: Vec<_> = doc.entities().map(|e| (e, Pen::of(e, doc.layer(e.layer).unwrap(), false))).collect();
            let mut bank = GlyphBank::default();
            for orientation in [PdfOrientation::Auto, PdfOrientation::Landscape, PdfOrientation::Portrait] {
                for show_frame in [true, false] {
                    let options = PdfOptions { orientation, show_frame, ..PdfOptions::default() };
                    let (page, sheet) = fit(&items, &options, &mut bank).unwrap();
                    let room = area(page, show_frame).size();
                    assert!(sheet.ink_size().cmple(room + Vec2::splat(1e-6)).all(), "{size}: {}", sheet.ink_size());
                    assert!(sheet.scale >= 1.0);
                }
            }
        }
    }
}
