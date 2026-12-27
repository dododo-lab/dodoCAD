//! 2D 도면과 입력 오버레이를 그리기 목록으로 바꾼다.

use crate::color::{self, Rgba, linear, linear_rgb};
use crate::draw_list::{DrawList, Stroke};
use crate::font::FontAtlas;
use dodo_core::entity::TEXT_LINE_SPACING;
use dodo_core::geom::{left, unit};
use dodo_core::{
    BoxMode, Camera2D, DimensionKind, Document, Entity, EntityId, Geometry, LineType, Mesh, Seg, SnapKind, Vec2,
};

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
    /// 배율·대칭의 변환 결과. 원본 위에 반투명하게 겹친다.
    pub ghost: Vec<Geometry>,
    /// 배율 기준점 또는 대칭축의 첫 점.
    pub base_point: Option<Vec2>,
    /// 대칭축의 두 점.
    pub axis: Option<(Vec2, Vec2)>,
    pub cursor: Option<Cursor>,
    /// Ortho/Polar 추적선(월드 기준점과 구속된 점).
    pub tracking: Option<(Vec2, Vec2)>,
    pub selection_box: Option<SelectionBox>,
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
const DIM_TEXT: f64 = 13.0;
const GHOST_ALPHA: f32 = 0.58;
/// 글자 대문자 높이 / em 비율. 세로 가운데 맞춤에 쓴다.
const CAP_HEIGHT: f64 = 0.72;
/// 내장 고정폭 글꼴을 AutoCAD 도면 표/표제란 자폭에 맞추기 위한 수평 폭 배율.
const CAD_TEXT_X_SCALE: f64 = 0.80;

struct Builder<'a> {
    scene: &'a Scene2D<'a>,
    viewport: Vec2,
    list: DrawList,
    atlas: &'a mut FontAtlas,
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
    let mut b = Builder { scene, viewport, list: DrawList::new(viewport), atlas };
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
        let dash: Vec<f64> = match st.line_type {
            LineType::Continuous => vec![],
            LineType::Center => CENTER_DASH.iter().map(|d| self.dp(*d)).collect(),
            LineType::Hidden => HIDDEN_DASH.iter().map(|d| self.dp(*d)).collect(),
        };
        let width = self.dp(st.width);
        self.list.stroke(points, closed, Stroke { width, color: st.color, selected: st.selected, dash: &dash });
    }

    fn path(&mut self, segs: &[Seg], closed: bool, st: Style) {
        let Some(first) = segs.first() else { return };
        // 최대 화면 오차 0.25px로 평탄화한다.
        let tolerance = 0.25 / self.scene.camera.px_per_mm;
        let mut points = vec![first.start()];
        segs.iter().for_each(|s| s.flatten_into(tolerance, &mut points));
        points.iter_mut().for_each(|p| *p = self.scene.camera.world_to_screen(*p, self.viewport));
        self.stroke(&points, closed, st);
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
        let selected = |e: &Entity| s.selection.contains(&e.id);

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
                self.entity(&e.geometry, style);
            }
        }
        for e in entities.iter().filter(|e| selected(e)) {
            self.handles(&e.geometry);
        }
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
                    self.list.text_scaled(
                        self.atlas,
                        line,
                        origin + down * i as f64,
                        dir,
                        size,
                        CAD_TEXT_X_SCALE,
                        color,
                    );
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
        let preview =
            Style { color: linear(color::PRIMARY, 1.0), width: 1.5, selected: false, line_type: LineType::Continuous };
        let ghost = Style { color: linear(color::PRIMARY, GHOST_ALPHA), ..preview };
        for (g, style) in o.preview.iter().map(|g| (g, preview)).chain(o.ghost.iter().map(|g| (g, ghost))) {
            if g.validate().is_ok() {
                self.entity(g, style);
            }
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
