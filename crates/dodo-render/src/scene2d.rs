//! 2D 도면과 입력 오버레이를 그리기 목록으로 바꾼다.

use crate::color::{self, Rgba, linear, linear_rgb};
use crate::draw_list::{DrawList, Stroke};
use crate::font::FontAtlas;
use dodo_core::entity::TEXT_LINE_SPACING;
use dodo_core::geom::{left, unit};
use dodo_core::{
    Aabb, BoxMode, Camera2D, DimensionKind, Document, Entity, EntityId, Geometry, LineType, Mesh, Seg, SnapKind, Vec2,
};
use std::collections::HashSet;
use std::mem::take;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    /// 손가락 오프셋을 이미 적용한 화면 위치.
    pub px: Vec2,
    /// 실제 터치점. 있으면 십자선과 보조선으로 잇는다.
    pub touch_px: Option<Vec2>,
    pub snap: Option<SnapKind>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionBox {
    pub start_px: Vec2,
    pub end_px: Vec2,
    pub mode: BoxMode,
}

/// PDF로 내보낼 영역. 월드 영역을 지금 카메라로 투영한 화면 좌표이며 PDF와 이력에는 남지 않는다.
///
/// 확정 전이고 두 점이 같으면 첫 모서리만 찍은 상태로 보고 표식 하나만 그린다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfCaptureOverlay {
    pub min_px: Vec2,
    pub max_px: Vec2,
    pub confirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loupe {
    pub center_px: Vec2,
    /// 확대해 보여 줄 화면 위치.
    pub focus_px: Vec2,
    pub diameter_px: f64,
    pub zoom: f64,
}

/// 문서에 속하지 않는 입력 상태.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overlay {
    pub preview: Vec<Geometry>,
    /// `preview`가 원본에 겹치는 모서리 편집 결과인지. 굵게 그리고 어두운 외곽선으로 원본과 구분한다.
    pub preview_on_original: bool,
    /// 모서리 편집에서 먼저 고른 변과 그 위의 선택점.
    pub picked: Option<(Seg, Vec2)>,
    /// 배율·대칭의 변환 결과. 원본 위에 반투명하게 겹친다.
    pub ghost: Vec<Geometry>,
    /// 연장으로 새로 생길 부분. 민트 점선으로 그린다.
    pub extension: Vec<Geometry>,
    /// 연장이 닿을 교점, 모따기의 절단점, 모깎기의 접점.
    pub markers: Vec<Vec2>,
    /// 배율 기준점 또는 대칭축의 첫 점.
    pub base_point: Option<Vec2>,
    /// 대칭축의 두 점.
    pub axis: Option<(Vec2, Vec2)>,
    pub cursor: Option<Cursor>,
    /// Ortho/Polar 추적선(월드 기준점과 구속된 점).
    pub tracking: Option<(Vec2, Vec2)>,
    pub selection_box: Option<SelectionBox>,
    pub pdf_capture: Option<PdfCaptureOverlay>,
    pub loupe: Option<Loupe>,
    pub hover: Option<EntityId>,
}

#[derive(Debug, Clone, Copy)]
pub struct Scene2D<'a> {
    pub doc: &'a Document,
    pub camera: Camera2D,
    pub selection: &'a [EntityId],
    pub overlay: &'a Overlay,
    /// 유효한 돌출 단면이 있으면 윗면 캡으로 재질 영역을 칠한다.
    pub profile: Option<&'a Mesh>,
    pub show_grid: bool,
    /// 디자인 px(dp) → 물리 px.
    pub density: f64,
}

const CENTER_DASH: [f64; 4] = [12.0, 4.0, 2.0, 4.0];
const HIDDEN_DASH: [f64; 2] = [6.0, 4.0];
const PDF_DASH: [f64; 2] = [7.0, 4.0];
/// 화면에서 긴 변이 이보다 짧은 형상은 점으로도 보이지 않는다(px).
const LOD_MIN_PX: f64 = 0.35;
const DIM_TEXT: f64 = 13.0;
const GHOST_ALPHA: f32 = 0.58;
/// 글자 대문자 높이 / em 비율. 세로 가운데 맞춤에 쓴다.
const CAP_HEIGHT: f64 = 0.72;
/// 내장 고정폭 글꼴을 AutoCAD 도면 표/표제란 자폭에 맞추기 위한 수평 폭 배율.
const CAD_TEXT_X_SCALE: f64 = 0.80;

/// 글자 하나가 차지할 수 있는 최대 폭(em). 폭을 장담할 수 없는 문자는 `None`이다.
fn max_advance(c: char) -> Option<f64> {
    match c {
        // 내장 고정폭 글꼴은 0.602em이다.
        '\0'..='\x7F' => Some(0.75),
        // 라틴 확장, 자모, CJK 문장 부호와 한자, 한글.
        '\u{80}'..='\u{24F}' | '\u{1100}'..='\u{11FF}' | '\u{3000}'..='\u{318F}' => Some(1.25),
        '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7A3}' => Some(1.25),
        _ => None,
    }
}

struct Builder<'a> {
    scene: &'a Scene2D<'a>,
    viewport: Vec2,
    list: DrawList,
    atlas: &'a mut FontAtlas,
    /// 형상마다 비우고 용량만 재사용한다.
    points_buf: Vec<Vec2>,
    dash_buf: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Style {
    color: Rgba,
    /// 디자인 px 선폭.
    width: f64,
    selected: bool,
    line_type: LineType,
}

/// `overlay`가 거짓이면 루페 안쪽 장면으로, 입력 오버레이 대신 테두리와 중심 표시를 그린다.
pub(crate) fn build(scene: &Scene2D, viewport: Vec2, atlas: &mut FontAtlas, overlay: bool) -> DrawList {
    let list = DrawList::new(viewport);
    let mut b = Builder { scene, viewport, list, atlas, points_buf: vec![], dash_buf: vec![] };
    b.document();
    if overlay {
        b.overlay();
    } else {
        b.loupe_frame();
    }
    b.list
}

impl Builder<'_> {
    fn px(&self, p: Vec2) -> Vec2 {
        self.scene.camera.world_to_screen(p, self.viewport)
    }
    fn dp(&self, v: f64) -> f64 {
        v * self.scene.density
    }
    /// 월드 방향을 화면 방향으로(+Y 뒤집힘).
    fn dir(v: Vec2) -> Vec2 {
        Vec2::new(v.x, -v.y)
    }

    fn stroke(&mut self, points: &[Vec2], closed: bool, st: Style) {
        let dash: &[f64] = match st.line_type {
            LineType::Continuous => &[],
            LineType::Center => &CENTER_DASH,
            LineType::Hidden => &HIDDEN_DASH,
        };
        self.dashed_stroke(points, closed, st, dash);
    }

    /// `dash`는 디자인 px(dp) 길이다.
    fn dashed_stroke(&mut self, points: &[Vec2], closed: bool, st: Style, dash: &[f64]) {
        let mut scaled = take(&mut self.dash_buf);
        scaled.clear();
        scaled.extend(dash.iter().map(|d| self.dp(*d)));
        let stroke = Stroke { width: self.dp(st.width), color: st.color, selected: st.selected, dash: &scaled };
        self.list.stroke(points, closed, stroke);
        self.dash_buf = scaled;
    }

    fn path(&mut self, segs: &[Seg], closed: bool, st: Style) {
        let Some(first) = segs.first() else { return };
        // 최대 화면 오차 0.25px로 평탄화한다.
        let tolerance = 0.25 / self.scene.camera.px_per_mm;
        let mut points = take(&mut self.points_buf);
        points.clear();
        points.push(first.start());
        segs.iter().for_each(|s| s.flatten_into(tolerance, &mut points));
        points.iter_mut().for_each(|p| *p = self.scene.camera.world_to_screen(*p, self.viewport));
        self.stroke(&points, closed, st);
        self.points_buf = points;
    }

    fn document(&mut self) {
        let s = *self.scene;
        if let Some(mesh) = s.profile {
            let tint = linear(color::PROFILE_FILL, 0.4);
            let points: Vec<Vec2> = mesh.indices[mesh.top_cap.clone()]
                .iter()
                .map(|&i| self.px(mesh.positions[i as usize].truncate()))
                .collect();
            self.list.fill(&points, tint);
        }
        // 선폭·광채·마커가 경계에서 잘리지 않도록 여유를 두고 컬링한다.
        let area = s.camera.visible_area(self.viewport, self.dp(48.0));
        // 치수 문자와 화살촉은 화면 크기가 고정이라 기하 경계를 벗어날 수 있다.
        let entities: Vec<&Entity> = s
            .doc
            .query(area.inflate(self.dp(80.0) / s.camera.px_per_mm))
            .into_iter()
            .filter(|e| s.doc.is_visible(e))
            .collect();
        let selection: HashSet<EntityId> = s.selection.iter().copied().collect();
        let selected = |e: &Entity| selection.contains(&e.id);

        for e in entities.iter().filter(|e| selected(e) && !matches!(e.geometry, Geometry::Text { .. })) {
            let glow = Style {
                color: linear(color::HIGHLIGHT, 0.18),
                width: 10.0,
                selected: false,
                line_type: LineType::Continuous,
            };
            self.path(&e.geometry.segments(), e.geometry.is_closed(), glow);
        }
        for annotation in [false, true] {
            for e in entities.iter().filter(|e| e.geometry.is_annotation() == annotation) {
                let Some(layer) = s.doc.layer(e.layer) else { continue };
                let base = if layer.locked { linear(color::LOCKED, 1.0) } else { linear_rgb(layer.color, 1.0) };
                let outline = layer.extrudable && !e.construction;
                let hover = s.overlay.hover == Some(e.id);
                let style = Style {
                    color: base,
                    width: if outline { 2.0 } else { 1.0 } + if hover { 1.0 } else { 0.0 },
                    selected: selected(e),
                    line_type: layer.line_type,
                };
                if annotation {
                    self.entity(&e.geometry, style);
                    continue;
                }
                let segs = e.geometry.segments();
                if style.selected || e.construction || !self.too_small(&segs) {
                    self.path(&segs, e.geometry.is_closed(), style);
                }
            }
        }
        for e in entities.iter().filter(|e| selected(e)) {
            self.handles(&e.geometry);
        }
    }

    /// 화면에 투영한 경계의 긴 변이 [`LOD_MIN_PX`]에 못 미치는지. 큰 좌표의 반올림 오차로 경계값을 빼지 않게 한다.
    fn too_small(&self, segs: &[Seg]) -> bool {
        let bounds = segs.iter().fold(Aabb::EMPTY, |b, s| b.union(s.bbox()));
        bounds.size().max_element() * self.scene.camera.px_per_mm < LOD_MIN_PX - 1e-6
    }

    /// 한 줄이 회전과 글자 크기를 넉넉히 잡아도 화면에 닿지 않는지. 폭을 장담할 수 없는 문자가 있으면 거짓이다.
    fn text_is_outside(&self, line: &str, origin: Vec2, dir: Vec2, size: f64) -> bool {
        let Some(em) = line.chars().map(max_advance).sum::<Option<f64>>() else { return false };
        // 기준선 위아래와 양끝으로 삐져나오는 획까지 덮는 여유.
        let (from, to) = (-size, (em * CAD_TEXT_X_SCALE + 1.0) * size);
        let (up, down) = (-1.5 * size, size);
        let corners = [(from, up), (to, up), (to, down), (from, down)].map(|(x, y)| origin + dir * x + left(dir) * y);
        let screen = Aabb { min: Vec2::ZERO, max: self.viewport }.inflate(2.0);
        !Aabb::from_points(corners).intersects(screen)
    }

    fn entity(&mut self, g: &Geometry, st: Style) {
        match g {
            Geometry::Dimension { dimension, .. } => {
                let label = g.dimension_label().unwrap_or_default();
                self.dimension(dimension, &label, Style { width: 1.0, line_type: LineType::Continuous, ..st });
            }
            Geometry::Text { position, height, rotation, content } => {
                let px = height * self.scene.camera.px_per_mm;
                if px < 2.0 {
                    return;
                }
                let color = if st.selected { linear(color::HIGHLIGHT, 1.0) } else { st.color };
                let (origin, dir) = (self.px(*position), Self::dir(unit(*rotation)));
                let down = left(dir) * px * TEXT_LINE_SPACING;
                // DXF 문자 높이는 대문자 높이이므로 em 크기로 환산한다.
                let size = px / CAP_HEIGHT;
                for (i, line) in content.split('\n').enumerate() {
                    let origin = origin + down * i as f64;
                    if self.text_is_outside(line, origin, dir, size) {
                        continue;
                    }
                    self.list.text_scaled(self.atlas, line, origin, dir, size, CAD_TEXT_X_SCALE, color);
                }
            }
            _ => self.path(&g.segments(), g.is_closed(), st),
        }
    }

    fn handles(&mut self, g: &Geometry) {
        if g.is_annotation() {
            return;
        }
        let segs = g.segments();
        // 정점이 매우 많은 형상은 핸들이 도면을 가리므로 양끝만 표시한다.
        let mut points: Vec<Vec2> =
            if segs.len() <= 64 { segs.iter().map(Seg::start).collect() } else { vec![segs[0].start()] };
        points.extend(segs.last().map(Seg::end));
        let (outer, inner) = (Vec2::splat(self.dp(4.0)), Vec2::splat(self.dp(2.5)));
        for p in points {
            let p = self.px(p);
            self.list.fill_rect(p - outer, p + outer, linear(color::HIGHLIGHT, 1.0));
            self.list.fill_rect(p - inner, p + inner, linear(color::BACKGROUND, 1.0));
        }
    }

    fn arrow(&mut self, tip: Vec2, dir: Vec2, color: Rgba) {
        let back = tip - dir * self.dp(9.0);
        let side = left(dir) * self.dp(3.0);
        self.list.fill(&[tip, back + side, back - side], color);
    }

    /// `center`에 가운데 맞춘 글자. 항상 왼쪽→오른쪽 또는 아래→위로 읽힌다.
    fn centered_text(&mut self, text: &str, center: Vec2, dir: Vec2, color: Rgba) {
        let dir = if dir.x < -1e-6 || (dir.x.abs() <= 1e-6 && dir.y > 0.0) { -dir } else { dir };
        let size = self.dp(DIM_TEXT);
        let w = f64::from(self.atlas.width(text, size as f32));
        // 축선과 그리드가 숫자를 가로지르지 않도록 바탕색 상자를 깐다.
        let (x, y) = (dir * (w * 0.5 + self.dp(3.0)), left(dir) * self.dp(8.0));
        let c = [center - x - y, center + x - y, center + x + y, center - x + y];
        self.list.fill(&[c[0], c[1], c[2], c[0], c[2], c[3]], linear(color::BACKGROUND, 0.85));
        let origin = center - dir * w * 0.5 + left(dir) * size * CAP_HEIGHT * 0.5;
        self.list.text(self.atlas, text, origin, dir, size, color);
    }

    fn dimension(&mut self, d: &DimensionKind, label: &str, st: Style) {
        let color = if st.selected { linear(color::HIGHLIGHT, 1.0) } else { st.color };
        let text_w = f64::from(self.atlas.width(label, self.dp(DIM_TEXT) as f32));
        let gap = text_w + self.dp(10.0);
        match *d {
            DimensionKind::Linear { a, b, offset } => {
                let (pa, pb) = (self.px(a), self.px(b));
                let Some(dir) = (pb - pa).try_normalize() else { return };
                let n = Self::dir(left((b - a).normalize())) * offset.signum();
                let far = n * offset.abs() * self.scene.camera.px_per_mm;
                let (qa, qb) = (pa + far, pb + far);
                for (p, q) in [(pa, qa), (pb, qb)] {
                    if p.distance(q) > self.dp(4.0) {
                        self.stroke(&[p + n * self.dp(4.0), q + n * self.dp(6.0)], false, st);
                    }
                }
                let len = qa.distance(qb);
                let mid = (qa + qb) * 0.5;
                if len > gap + self.dp(24.0) {
                    self.stroke(&[qa, mid - dir * gap * 0.5], false, st);
                    self.stroke(&[mid + dir * gap * 0.5, qb], false, st);
                    self.arrow(qa, -dir, color);
                    self.arrow(qb, dir, color);
                    self.centered_text(label, mid, dir, color);
                } else {
                    // 좁으면 화살촉을 바깥에, 문자를 치수선 너머에 둔다.
                    let tail = dir * self.dp(18.0);
                    self.stroke(&[qa - tail, qb + tail], false, st);
                    self.arrow(qa, dir, color);
                    self.arrow(qb, -dir, color);
                    self.centered_text(label, mid + n * self.dp(12.0), dir, color);
                }
            }
            DimensionKind::Radius { center, edge } => {
                let (c, e) = (self.px(center), self.px(edge));
                let Some(dir) = (e - c).try_normalize() else { return };
                let elbow = e + dir * self.dp(18.0);
                self.stroke(&[c, elbow], false, st);
                self.arrow(e, dir, color);
                self.shelf_text(elbow, dir.x, label, st, color);
            }
            DimensionKind::Angular { vertex, radius, start, sweep } => {
                let r_px = radius * self.scene.camera.px_per_mm;
                let half_gap = (gap * 0.5 / r_px.max(1.0)).min(sweep * 0.5);
                let mid = start + sweep * 0.5;
                for (from, to) in [(start, mid - half_gap), (mid + half_gap, start + sweep)] {
                    if to > from {
                        self.path(&[Seg::Arc { center: vertex, radius, start: from, sweep: to - from }], false, st);
                    }
                }
                let (s, e) = (vertex + unit(start) * radius, vertex + unit(start + sweep) * radius);
                self.arrow(self.px(s), Self::dir(-left(unit(start))), color);
                self.arrow(self.px(e), Self::dir(left(unit(start + sweep))), color);
                self.centered_text(label, self.px(vertex + unit(mid) * radius), Vec2::X, color);
            }
            DimensionKind::Leader { tip, elbow } => {
                let (t, e) = (self.px(tip), self.px(elbow));
                let Some(dir) = (t - e).try_normalize() else { return };
                self.stroke(&[t, e], false, st);
                self.arrow(t, dir, color);
                self.shelf_text(e, e.x - t.x, label, st, color);
            }
        }
    }

    /// 꺾인 점에서 가로 선반을 긋고 그 끝에 글자를 둔다.
    fn shelf_text(&mut self, elbow: Vec2, side: f64, label: &str, st: Style, color: Rgba) {
        let sign = if side < 0.0 { -1.0 } else { 1.0 };
        let end = elbow + Vec2::X * sign * self.dp(14.0);
        self.stroke(&[elbow, end], false, st);
        let w = f64::from(self.atlas.width(label, self.dp(DIM_TEXT) as f32));
        self.centered_text(label, end + Vec2::X * sign * (w * 0.5 + self.dp(5.0)), Vec2::X, color);
    }

    fn overlay(&mut self) {
        let o = self.scene.overlay;
        if let Some(c) = &o.pdf_capture {
            self.pdf_capture(c);
        }
        let width = if o.preview_on_original { 3.0 } else { 1.5 };
        let preview =
            Style { color: linear(color::PRIMARY, 1.0), width, selected: false, line_type: LineType::Continuous };
        if let Some((edge, _)) = o.picked {
            self.path(&[edge], false, Style { width: 2.0, ..preview });
        }
        if o.preview_on_original {
            let outline = Style { color: linear(color::BACKGROUND, 1.0), width: width + 3.0, ..preview };
            for g in o.preview.iter().filter(|g| g.validate().is_ok()) {
                self.entity(g, outline);
            }
        }
        let ghost = Style { color: linear(color::PRIMARY, GHOST_ALPHA), ..preview };
        for (g, style) in o.preview.iter().map(|g| (g, preview)).chain(o.ghost.iter().map(|g| (g, ghost))) {
            if g.validate().is_ok() {
                self.entity(g, style);
            }
        }
        let extension = Style { width: 2.0, line_type: LineType::Hidden, ..preview };
        for g in o.extension.iter().filter(|g| g.validate().is_ok()) {
            self.entity(g, extension);
        }
        let picked = o.picked.iter().map(|(_, p)| (p, color::PRIMARY));
        for (p, hex) in picked.chain(o.markers.iter().map(|p| (p, color::EDIT_POINT))) {
            let (p, half) = (self.px(*p), Vec2::splat(self.dp(4.0)));
            self.list.fill_rect(p - half, p + half, linear(hex, 1.0));
        }
        if let Some((a, b)) = o.axis {
            let st = Style {
                color: linear(color::MIRROR_AXIS, 1.0),
                width: 2.0,
                selected: false,
                line_type: LineType::Hidden,
            };
            self.stroke(&[self.px(a), self.px(b)], false, st);
        }
        if let Some(p) = o.base_point {
            let (p, outer, inner) = (self.px(p), Vec2::splat(self.dp(5.0)), Vec2::splat(self.dp(3.0)));
            self.list.fill_rect(p - outer, p + outer, linear(color::PRIMARY, 1.0));
            self.list.fill_rect(p - inner, p + inner, linear(color::BACKGROUND, 1.0));
        }
        if let Some((from, to)) = o.tracking {
            let st =
                Style { color: linear(color::TRACKING, 0.8), width: 1.0, selected: false, line_type: LineType::Hidden };
            self.stroke(&[self.px(from), self.px(to)], false, st);
        }
        if let Some(b) = o.selection_box {
            let (hex, line_type) = match b.mode {
                BoxMode::Window => (color::WINDOW_BOX, LineType::Continuous),
                BoxMode::Crossing => (color::CROSSING_BOX, LineType::Hidden),
            };
            let (s, e) = (b.start_px, b.end_px);
            self.list.fill_rect(s, e, linear(hex, 0.12));
            let corners = [s, Vec2::new(e.x, s.y), e, Vec2::new(s.x, e.y)];
            self.stroke(&corners, true, Style { color: linear(hex, 1.0), width: 1.0, selected: false, line_type });
        }
        if let Some(c) = o.cursor {
            self.cursor(&c);
        }
    }

    /// 바깥 딤 → 안쪽 틴트 → 점선 → 모서리 표식 순서로 그린다. 받는 좌표는 이미 물리 px다.
    fn pdf_capture(&mut self, c: &PdfCaptureOverlay) {
        if !(c.min_px.is_finite() && c.max_px.is_finite()) {
            return;
        }
        let (min, max) = (c.min_px.min(c.max_px), c.min_px.max(c.max_px));
        let mint = linear(color::PRIMARY, 1.0);
        let square = |b: &mut Self, p: Vec2, side: f64, color: Rgba| {
            let half = Vec2::splat(b.dp(side) * 0.5);
            b.list.fill_rect(p - half, p + half, color);
        };
        if min == max && !c.confirmed {
            square(self, min, 8.0, mint);
            return;
        }
        // 네 면은 서로도, 안쪽과도 겹치지 않아 어디서나 딤이 한 번만 합성된다.
        let screen = self.viewport;
        let (lo, hi) = (min.clamp(Vec2::ZERO, screen), max.clamp(Vec2::ZERO, screen));
        let mask = linear(color::PDF_MASK, 0.42);
        for (a, b, color) in [
            (Vec2::ZERO, Vec2::new(screen.x, lo.y), mask),
            (Vec2::new(0.0, hi.y), screen, mask),
            (Vec2::new(0.0, lo.y), Vec2::new(lo.x, hi.y), mask),
            (Vec2::new(hi.x, lo.y), Vec2::new(screen.x, hi.y), mask),
            (lo, hi, linear(color::PRIMARY, 0.08)),
        ] {
            if b.cmpgt(a).all() {
                self.list.fill_rect(a, b, color);
            }
        }
        let corners = [min, Vec2::new(max.x, min.y), max, Vec2::new(min.x, max.y)];
        let border = Style {
            color: linear(color::PRIMARY, if c.confirmed { 1.0 } else { 0.78 }),
            width: 2.0,
            selected: false,
            line_type: LineType::Continuous,
        };
        self.dashed_stroke(&corners, true, border, &PDF_DASH);
        for p in corners {
            square(self, p, 8.0, mint);
            if c.confirmed {
                square(self, p, 4.0, linear(color::PDF_HANDLE_CORE, 1.0));
            }
        }
    }

    fn loupe_frame(&mut self) {
        let center = self.viewport * 0.5;
        let snap = self.scene.overlay.cursor.and_then(|c| c.snap);
        let color = linear(snap.map_or(color::CROSSHAIR, color::snap), 1.0);
        for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            let (a, b) = (center + d * self.dp(4.0), center + d * self.dp(14.0));
            self.list.line(a, b, Stroke::solid(self.dp(1.0), color));
        }
        let width = self.dp(2.0);
        let r = center.x - width * 0.5;
        let ring: Vec<Vec2> = (0..96).map(|i| center + unit(f64::from(i) / 96.0 * std::f64::consts::TAU) * r).collect();
        self.list.stroke(&ring, true, Stroke::solid(width, linear(color::OUTLINE_VARIANT, 1.0)));
    }

    fn cursor(&mut self, c: &Cursor) {
        let color = linear(c.snap.map_or(color::CROSSHAIR, color::snap), 1.0);
        let thin = Stroke::solid(self.dp(1.0), color);
        if let Some(t) = c.touch_px {
            let v = c.px - t;
            if v.length() > self.dp(12.0) {
                let faint = Stroke::solid(self.dp(1.0), linear(color::CROSSHAIR, 0.35));
                self.list.line(t, c.px - v.normalize() * self.dp(10.0), faint);
            }
        }
        // 길이 42dp, 중앙 공백 6dp.
        for d in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
            self.list.line(c.px + d * self.dp(3.0), c.px + d * self.dp(21.0), thin);
        }
        if let Some(kind) = c.snap {
            self.marker(kind, c.px, color);
        }
    }

    /// 16dp 스냅 마커. 화면 좌표라 줌과 무관하게 크기가 유지된다.
    fn marker(&mut self, kind: SnapKind, p: Vec2, color: Rgba) {
        let r = self.dp(8.0);
        let st = Stroke::solid(self.dp(2.0), color);
        let at = |x: f64, y: f64| p + Vec2::new(x, y) * r;
        match kind {
            SnapKind::Endpoint => {
                self.list.stroke(&[at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)], true, st)
            }
            SnapKind::Midpoint => self.list.stroke(&[at(0.0, -1.0), at(1.0, 0.9), at(-1.0, 0.9)], true, st),
            SnapKind::Center => {
                let ring: Vec<Vec2> =
                    (0..32).map(|i| p + unit(f64::from(i) / 32.0 * std::f64::consts::TAU) * r).collect();
                self.list.stroke(&ring, true, st)
            }
            SnapKind::Quadrant => {
                self.list.stroke(&[at(0.0, -1.1), at(1.1, 0.0), at(0.0, 1.1), at(-1.1, 0.0)], true, st)
            }
            SnapKind::Intersection => {
                self.list.line(at(-1.0, -1.0), at(1.0, 1.0), st);
                self.list.line(at(1.0, -1.0), at(-1.0, 1.0), st);
            }
            SnapKind::Perpendicular => {
                self.list.stroke(&[at(-1.0, -1.0), at(-1.0, 1.0), at(1.0, 1.0)], false, st);
                self.list.stroke(
                    &[at(-1.0, 0.1), at(-0.1, 0.1), at(-0.1, 1.0)],
                    false,
                    Stroke::solid(self.dp(1.0), color),
                );
            }
            SnapKind::Grid => {
                self.list.line(at(-0.6, 0.0), at(0.6, 0.0), st);
                self.list.line(at(0.0, -0.6), at(0.0, 0.6), st);
            }
            SnapKind::Ortho => {
                self.list.stroke(&[at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0)], false, st);
                let horizontal =
                    self.scene.overlay.tracking.is_none_or(|(a, b)| (b.x - a.x).abs() >= (b.y - a.y).abs());
                let axis = if horizontal { "X" } else { "Y" };
                self.centered_text(axis, at(2.4, -1.4), Vec2::X, color);
            }
            SnapKind::Polar => {
                for a in [0.0, 30.0, 60.0, 90.0f64] {
                    self.list.line(
                        p,
                        p + Self::dir(unit(a.to_radians())) * r * 1.2,
                        Stroke::solid(self.dp(1.0), color),
                    );
                }
                if let Some((a, b)) = self.scene.overlay.tracking {
                    let deg = dodo_core::geom::norm_angle((b - a).to_angle()).to_degrees();
                    self.centered_text(&format!("{deg:.0}°"), at(4.0, -1.8), Vec2::X, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dodo_core::{Command, Editor};

    const VIEW: Vec2 = Vec2::new(200.0, 100.0);

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }
    fn list(ed: &Editor, camera: Camera2D, overlay: &Overlay, density: f64, atlas: &mut FontAtlas) -> DrawList {
        let scene = Scene2D {
            doc: ed.doc(),
            camera,
            selection: ed.selection(),
            overlay,
            profile: None,
            show_grid: false,
            density,
        };
        build(&scene, VIEW, atlas, true)
    }
    fn plain(ed: &Editor, camera: Camera2D) -> DrawList {
        list(ed, camera, &Overlay::default(), 1.0, &mut FontAtlas::new())
    }
    fn draw(ed: &mut Editor, g: Geometry) -> EntityId {
        ed.execute(Command::Draw { layer: None, geometry: vec![g] }).unwrap()[0]
    }

    #[test]
    fn lod_skips_only_shapes_below_the_threshold() {
        let line = |len: f64| Geometry::Line { a: v(3.0, 2.0), b: v(3.0 + len, 2.0) };
        let camera = |px_per_mm| Camera2D { center: v(3.0, 2.0), px_per_mm };
        let segments = |g: Geometry, px_per_mm| {
            let mut ed = Editor::default();
            draw(&mut ed, g);
            plain(&ed, camera(px_per_mm)).segments.len()
        };
        assert_eq!(segments(line(0.0349), 10.0), 0);
        assert_eq!(segments(line(0.035), 10.0), 1, "0.35px는 그린다");
        assert_eq!(segments(line(0.0351), 10.0), 1);
        assert_eq!(segments(line(0.0349), 11.0), 1, "확대하면 다시 보인다");
        // 짧은 변이 아니라 긴 변으로 판단한다.
        let sliver = Geometry::Rectangle { center: v(3.0, 2.0), width: 4.0, height: 0.001, rotation: 0.0 };
        assert!(segments(sliver, 10.0) > 0);
        assert_eq!(segments(Geometry::Circle { center: v(3.0, 2.0), radius: 0.017 }, 10.0), 0);
        assert!(segments(Geometry::Circle { center: v(3.0, 2.0), radius: 0.0175 }, 10.0) > 0);
    }

    #[test]
    fn lod_keeps_selection_construction_annotations_and_overlays() {
        let camera = Camera2D { center: Vec2::ZERO, px_per_mm: 0.01 };
        let tiny = Geometry::Line { a: v(0.0, 0.0), b: v(5.0, 0.0) };
        let mut ed = Editor::default();
        let id = draw(&mut ed, tiny.clone());
        assert!(plain(&ed, camera).segments.is_empty());
        ed.select([id]);
        let selected = plain(&ed, camera);
        assert!(selected.segments.iter().any(|s| s.selected == 1) && !selected.triangles.is_empty(), "선과 핸들");
        ed.select([]);

        let preview = Overlay { preview: vec![tiny], ..Default::default() };
        assert_eq!(list(&ed, camera, &preview, 1.0, &mut FontAtlas::new()).segments.len(), 1);

        let mut ed = Editor::default();
        let dimension = DimensionKind::Linear { a: v(0.0, 0.0), b: v(5.0, 0.0), offset: 3.0 };
        draw(&mut ed, Geometry::Dimension { dimension, text: None });
        let list = plain(&ed, camera);
        assert!(!list.segments.is_empty() && !list.triangles.is_empty(), "치수선과 문자");

        // 샘플의 중심선은 작도 보조 형상이다. 아주 작게 줄이면 외곽은 빠지고 보조선만 남는다.
        let ed = Editor::new(dodo_core::sample::bracket());
        let far = Camera2D { center: Vec2::ZERO, px_per_mm: 1e-3 };
        let shown = plain(&ed, far).segments;
        let guide = linear_rgb(ed.doc().layer(dodo_core::document::layers::CENTER).unwrap().color, 1.0);
        let outline = linear_rgb(ed.doc().layer(dodo_core::document::layers::OUTLINE).unwrap().color, 1.0);
        assert!(shown.iter().any(|s| s.color == guide) && shown.iter().all(|s| s.color != outline));
    }

    fn text(position: Vec2, rotation: f64, content: &str) -> Editor {
        let mut ed = Editor::default();
        draw(&mut ed, Geometry::Text { position, height: 10.0, rotation, content: content.into() });
        ed
    }

    /// 화면에 닿는 글자는 하나도 빠지지 않고, 완전히 벗어난 문자만 글꼴 배치를 건너뛴다.
    #[test]
    fn only_fully_hidden_text_skips_layout() {
        // 한 px가 1mm이고 화면은 x ±100, y ±50이다.
        let camera = Camera2D { center: Vec2::ZERO, px_per_mm: 1.0 };
        let visible = |l: &DrawList| {
            l.triangles.chunks(6).any(|q| {
                let b = Aabb::from_points(q.iter().map(|t| v(f64::from(t.pos[0]), f64::from(t.pos[1]))));
                b.intersects(Aabb { min: Vec2::ZERO, max: VIEW })
            })
        };
        let (mut kept, mut skipped) = (0, 0);
        let mut atlas = FontAtlas::new();
        for content in ["AWgj|", "한글도면", "A한"] {
            for turn in 0..12 {
                let rotation = f64::from(turn) * 0.55;
                for step in 0..60 {
                    let u = unit(f64::from(step) * 0.7);
                    let p = u * (60.0 + f64::from(step) * 1.7);
                    let ed = text(p, rotation, content);
                    // 배치를 건너뛰지 않은 기준 목록.
                    let mut full = DrawList::new(VIEW);
                    let origin = camera.world_to_screen(p, VIEW);
                    let dir = Builder::dir(unit(rotation));
                    let size = 10.0 / CAP_HEIGHT;
                    full.text_scaled(&mut atlas, content, origin, dir, size, CAD_TEXT_X_SCALE, [1.0; 4]);
                    let drawn = list(&ed, camera, &Overlay::default(), 1.0, &mut atlas);
                    if drawn.triangles.is_empty() {
                        assert!(!visible(&full), "{content} {p} {rotation}");
                        skipped += 1;
                    } else {
                        assert_eq!(drawn.triangles.len(), full.triangles.len(), "일부만 보여도 전부 배치한다");
                        kept += 1;
                    }
                }
            }
        }
        assert!(kept > 500 && skipped > 200, "{kept} {skipped}");
        // 건너뛴 문자는 새 아틀라스에 글자를 하나도 올리지 않는다.
        let mut fresh = FontAtlas::new();
        fresh.dirty = false;
        list(&text(v(130.0, 0.0), 0.0, "한글"), camera, &Overlay::default(), 1.0, &mut fresh);
        assert!(!fresh.dirty);
    }

    #[test]
    fn text_lines_are_judged_separately_and_unknown_glyphs_are_drawn() {
        let camera = Camera2D { center: Vec2::ZERO, px_per_mm: 1.0 };
        let count = |ed: &Editor| plain(ed, camera).triangles.len();
        // 첫 줄은 화면 위로 벗어나고 넷째 줄은 화면 안에 있다.
        assert_eq!(count(&text(v(0.0, 75.0), 0.0, "HH\nHH\nHH\nHH")) % 12, 0);
        assert!((12..48).contains(&count(&text(v(0.0, 75.0), 0.0, "HH\nHH\nHH\nHH"))));
        // 폭을 장담할 수 없는 문자가 섞이면 판단하지 않고 그린다.
        assert_eq!(count(&text(v(130.0, 0.0), 0.0, "A")), 0);
        assert!(count(&text(v(130.0, 0.0), 0.0, "A⌀")) > 0);
    }

    fn capture(min: Vec2, max: Vec2, confirmed: bool, density: f64) -> DrawList {
        let pdf_capture = Some(PdfCaptureOverlay { min_px: min, max_px: max, confirmed });
        let overlay = Overlay { pdf_capture, ..Default::default() };
        list(&Editor::default(), Camera2D::default(), &overlay, density, &mut FontAtlas::new())
    }
    /// 단색 사각형의 (최소, 최대, 색).
    fn rects(l: &DrawList) -> Vec<([f32; 2], [f32; 2], Rgba)> {
        l.triangles.chunks(6).map(|q| (q[0].pos, q[2].pos, q[0].color)).collect()
    }

    /// 연장은 2dp 점선, 교점은 화면 크기가 일정한 8dp 표식이다.
    #[test]
    fn extension_is_dashed_with_fixed_size_markers() {
        for (px_per_mm, density) in [(1.0, 1.0), (4.0, 2.0)] {
            let camera = Camera2D { center: Vec2::ZERO, px_per_mm };
            let extension = vec![Geometry::Line { a: v(-10.0, 0.0), b: v(10.0, 0.0) }];
            let overlay = Overlay { extension, markers: vec![v(10.0, 0.0)], ..Default::default() };
            let l = list(&Editor::default(), camera, &overlay, density, &mut FontAtlas::new());
            assert!(l.segments.len() > 1, "점선은 여러 조각이다");
            let [(min, max, color)] = rects(&l)[..] else { panic!() };
            assert_eq!(color, linear(color::EDIT_POINT, 1.0));
            assert!((f64::from(max[0] - min[0]) - 8.0 * density).abs() < 1e-4);
        }
    }

    /// 먼저 고른 변은 민트 표식, 결과는 어두운 외곽선 위의 3dp 실선과 시안 표식이다.
    #[test]
    fn corner_preview_stands_out_from_the_original() {
        let camera = Camera2D { center: Vec2::ZERO, px_per_mm: 1.0 };
        let picked = Some((Seg::line(v(0.0, 0.0), v(40.0, 0.0)), v(30.0, 0.0)));
        let waiting = Overlay { picked, ..Default::default() };
        let l = list(&Editor::default(), camera, &waiting, 1.0, &mut FontAtlas::new());
        assert_eq!((l.segments.len(), rects(&l).len()), (1, 1));
        assert_eq!(rects(&l)[0].2, linear(color::PRIMARY, 1.0));
        let overlay = Overlay {
            preview: vec![Geometry::Line { a: v(10.0, 0.0), b: v(0.0, 10.0) }],
            preview_on_original: true,
            markers: vec![v(10.0, 0.0), v(0.0, 10.0)],
            ..waiting
        };
        let l = list(&Editor::default(), camera, &overlay, 1.0, &mut FontAtlas::new());
        assert_eq!(l.segments.len(), 3, "고른 변, 외곽선, 결과");
        let colors: Vec<_> = rects(&l).iter().map(|r| r.2).collect();
        let edit = linear(color::EDIT_POINT, 1.0);
        assert_eq!(colors, [linear(color::PRIMARY, 1.0), edit, edit]);
    }

    #[test]
    fn pdf_capture_draws_in_spec_order() {
        let mint = linear(color::PRIMARY, 1.0);
        let (mask, tint) = (linear(color::PDF_MASK, 0.42), linear(color::PRIMARY, 0.08));
        let core = linear(color::PDF_HANDLE_CORE, 1.0);
        let l = capture(v(50.0, 20.0), v(150.0, 70.0), true, 1.0);
        let r = rects(&l);
        assert_eq!(
            r[..5],
            [
                ([0.0, 0.0], [200.0, 20.0], mask),
                ([0.0, 70.0], [200.0, 100.0], mask),
                ([0.0, 20.0], [50.0, 70.0], mask),
                ([150.0, 20.0], [200.0, 70.0], mask),
                ([50.0, 20.0], [150.0, 70.0], tint),
            ]
        );
        assert_eq!(r[5], ([46.0, 16.0], [54.0, 24.0], mint));
        assert_eq!(r[6], ([48.0, 18.0], [52.0, 22.0], core));
        assert_eq!(r.len(), 13);
        // 딤과 틴트 다음에 점선, 그 위에 표식.
        use crate::draw_list::DrawCmd::{Segments, Triangles};
        assert!(matches!(l.commands[..], [Triangles(ref a), Segments(_), Triangles(_)] if *a == (0..30)));
        assert!(l.segments.iter().all(|s| s.color == mint && s.width_px == 2.0));
        assert_eq!((l.segments[0].a, l.segments[0].b), ([50.0, 20.0], [57.0, 20.0]), "좌상단에서 7dp 선으로 시작한다");
        assert_eq!((l.segments[1].a, l.segments[1].b), ([61.0, 20.0], [68.0, 20.0]), "4dp를 비운다");

        let dragging = capture(v(50.0, 20.0), v(150.0, 70.0), false, 1.0);
        assert_eq!(rects(&dragging).len(), 9, "확정 전에는 표식 속을 채워 둔다");
        assert!(dragging.segments.iter().all(|s| s.color == linear(color::PRIMARY, 0.78)));
        // 두 점의 순서가 뒤집혀도 같은 그림이다.
        for (a, b) in [(v(150.0, 70.0), v(50.0, 20.0)), (v(150.0, 20.0), v(50.0, 70.0))] {
            assert_eq!(rects(&capture(a, b, false, 1.0)), rects(&dragging));
        }
    }

    #[test]
    fn pdf_capture_first_point_density_and_offscreen_corners() {
        let p = v(80.0, 40.0);
        let first = capture(p, p, false, 2.0);
        assert_eq!(rects(&first), [([72.0, 32.0], [88.0, 48.0], linear(color::PRIMARY, 1.0))]);
        assert!(first.segments.is_empty());

        // 밀도는 선과 표식에만 적용하고 이미 물리 px인 좌표에는 적용하지 않는다.
        let l = capture(v(50.0, 20.0), v(150.0, 70.0), true, 2.0);
        assert_eq!(rects(&l)[4].0, [50.0, 20.0]);
        assert_eq!(rects(&l)[5], ([42.0, 12.0], [58.0, 28.0], linear(color::PRIMARY, 1.0)));
        assert_eq!((l.segments[0].b, l.segments[0].width_px), ([64.0, 20.0], 4.0));

        // 화면 밖 모서리는 가장자리로 당기지 않으며 면적이 없는 면은 만들지 않는다.
        let l = capture(v(-30.0, 20.0), v(150.0, 400.0), true, 1.0);
        let r = rects(&l);
        assert_eq!(r.iter().filter(|x| x.2 == linear(color::PDF_MASK, 0.42)).count(), 2);
        assert!(r.contains(&([-34.0, 16.0], [-26.0, 24.0], linear(color::PRIMARY, 1.0))));
        // 영역이 화면을 완전히 벗어나면 화면 전체가 한 번만 어두워진다.
        for (a, b) in [(v(300.0, 20.0), v(400.0, 70.0)), (v(-90.0, -90.0), v(-10.0, -10.0))] {
            let area = |x: &&([f32; 2], [f32; 2], Rgba)| x.2 == linear(color::PDF_MASK, 0.42);
            let l = rects(&capture(a, b, true, 1.0));
            let total: f32 = l.iter().filter(area).map(|(a, b, _)| (b[0] - a[0]) * (b[1] - a[1])).sum();
            assert_eq!(total, 200.0 * 100.0);
        }
        assert!(rects(&capture(Vec2::NAN, p, true, 1.0)).is_empty());
        assert!(rects(&plain(&Editor::default(), Camera2D::default())).is_empty(), "기본값은 아무것도 그리지 않는다");
    }
}
