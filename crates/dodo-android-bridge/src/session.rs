//! 도구·입력·치수·시점을 관리하는 편집 세션. 스레드와 GPU를 알지 못한다.

use crate::protocol::{Action, ApiError, ErrorCode, Pointer, TouchEvent};
use dodo_core::document::{layers, parse_hex};
use dodo_core::geom::{left, norm_angle, path_area, unit};
use dodo_core::snap::PointerOffset;
use dodo_core::{
    Aabb, BoxMode, CadError, Camera2D, Camera3D, Command, DimensionKind, Document, Editor, EntityId, Geometry, LayerId,
    Mesh, PolyVertex, Seg, Similarity, SnapHit, SnapKind, SnapQuery, SnapSettings, Vec2, dwg_io, dxf_io, edit, extrude,
    json_io,
    pdf_io::{self, PdfOptions, PdfOrientation, PdfScope},
    sample, stl,
};
use dodo_render::{Cursor, Frame, Loupe, Overlay, PdfCaptureOverlay, Scene2D, Scene3D, SelectionBox};
use glam::DVec3;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};

mod actions;
mod summary;
#[cfg(test)]
mod tests;

type ApiResult<T = ()> = Result<T, ApiError>;

const SLOP_DP: f64 = 8.0;
const SNAP_ENTER_DP: f64 = 14.0;
const SNAP_EXIT_DP: f64 = 20.0;
const PICK_DP: f64 = 16.0;
const LOUPE_DP: f64 = 104.0;
const LOUPE_ZOOM: f64 = 2.5;
const LOUPE_DWELL_NS: i64 = 300_000_000;
const HAPTIC_INTERVAL_NS: i64 = 80_000_000;
/// 이 간격 안에서 이어진 높이 변경은 한 번의 드래그로 보고 이력 하나로 묶는다.
const HEIGHT_DRAG_NS: i64 = 500_000_000;
/// 미리보기 비용을 제한한다.
const MAX_PREVIEW_ENTITIES: usize = 200;
const MAX_PLAN_FILL_ENTITIES: usize = 5_000;
/// 도면 전체가 단면이 아닐 때 2D 채움을 시도할 선택 수의 상한. 넘으면 채움만 생략한다.
const MAX_PLAN_FILL_SELECTION: usize = 256;
/// 배율 드래그의 시작점은 기준점에서 이만큼 떨어져야 비율이 안정적이다.
const SCALE_START_DP: f64 = 4.0;
const DEFAULT_TEXT_HEIGHT_MM: f64 = 5.0;
/// 길이를 입력하지 않았을 때의 모깎기 반경과 모따기 거리.
const DEFAULT_CORNER_MM: f64 = 5.0;
/// 스크롤 한 칸의 배율은 `exp(SCROLL_ZOOM)`이다.
const SCROLL_ZOOM: f64 = 0.15;
/// 이 값 이하의 폭이나 높이는 PDF 영역으로 받지 않는다(mm).
const MIN_PDF_REGION_MM: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Line,
    Polyline,
    Circle,
    Arc,
    Rectangle,
    Text,
    Move,
    Copy,
    Rotate,
    Scale,
    Mirror,
    Offset,
    Trim,
    Extend,
    Fillet,
    Chamfer,
    Delete,
    Distance,
    Angle,
    Radius,
    Area,
    Extrude,
    Orbit,
    Fit,
    /// PDF로 내보낼 영역 지정. 파일 메뉴에서만 들어간다.
    PdfArea,
}

impl Tool {
    pub const ALL: [(Self, &'static str); 26] = [
        (Self::Select, "select"),
        (Self::Line, "line"),
        (Self::Polyline, "polyline"),
        (Self::Circle, "circle"),
        (Self::Arc, "arc"),
        (Self::Rectangle, "rectangle"),
        (Self::Text, "text"),
        (Self::Move, "move"),
        (Self::Copy, "copy"),
        (Self::Rotate, "rotate"),
        (Self::Scale, "scale"),
        (Self::Mirror, "mirror"),
        (Self::Offset, "offset"),
        (Self::Trim, "trim"),
        (Self::Extend, "extend"),
        (Self::Fillet, "fillet"),
        (Self::Chamfer, "chamfer"),
        (Self::Delete, "delete"),
        (Self::Distance, "distance"),
        (Self::Angle, "angle"),
        (Self::Radius, "radius"),
        (Self::Area, "area"),
        (Self::Extrude, "extrude"),
        (Self::Orbit, "orbit"),
        (Self::Fit, "fit"),
        (Self::PdfArea, "pdfArea"),
    ];
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(t, _)| *t == self).map_or("select", |(_, n)| n)
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(t, _)| *t)
    }
    fn is_solid(self) -> bool {
        matches!(self, Self::Extrude | Self::Orbit)
    }
    fn draws(self) -> bool {
        matches!(self, Self::Line | Self::Polyline | Self::Circle | Self::Arc | Self::Rectangle | Self::Text)
    }
    /// 점을 지정하는 도구. 나머지는 형상을 고른다.
    fn takes_points(self) -> bool {
        self.draws() || self.transforms() || matches!(self, Self::Move | Self::Copy | Self::Rotate | Self::Distance)
    }
    /// 선택이 없으면 먼저 형상을 고르게 하는 변환 도구.
    fn transforms(self) -> bool {
        matches!(self, Self::Scale | Self::Mirror)
    }
    fn needs_selection(self) -> bool {
        matches!(self, Self::Move | Self::Copy | Self::Rotate)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Plan,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Gesture {
    Idle,
    Press {
        id: i32,
        start: Vec2,
        last: Vec2,
        moved: bool,
        pen: bool,
    },
    /// 두 손가락 탐색.
    Navigate {
        mid: Vec2,
        distance: f64,
        angle: f64,
    },
    /// 우클릭·중클릭·펜 배럴을 누른 채 끄는 탐색. 버튼을 먼저 놓아도 뗄 때까지 확정하지 않는다.
    ButtonDrag {
        id: i32,
        last: Vec2,
    },
    /// 탐색이 끝난 뒤 남은 손가락이 점을 찍지 못하게 모두 뗄 때까지 무시한다.
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Aim {
    px: Vec2,
    touch_px: Option<Vec2>,
    /// 스냅과 구속을 적용한 월드 좌표.
    point: Vec2,
    snap: Option<SnapHit>,
    candidates: usize,
    still_since_ns: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastEdit {
    Line(EntityId),
    Circle(EntityId),
}

/// PDF 영역 지정의 진행 상태. 객체 선택과 섞이지 않게 따로 두며 좌표는 모두 월드 mm다.
#[derive(Debug, Clone, Copy, Default)]
struct PdfCapture {
    /// 탭으로 찍은 첫 모서리.
    corner: Option<Vec2>,
    /// 끄는 중인 두 모서리. 손을 떼기 전에는 확정하지 않는다.
    drag: Option<(Vec2, Vec2)>,
    region: Option<Aabb>,
}

/// `export_pdf_with_options`가 받는 JSON.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PdfRequest {
    scope: ScopeName,
    orientation: OrientationName,
    show_frame: bool,
    color_mode: ColorName,
    /// 영역 출력에서만 해석한다. `null`은 생략이 아니라 잘못된 값이다.
    #[serde(default, deserialize_with = "present")]
    region: Option<Value>,
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum ScopeName {
    All,
    Region,
    Selection,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum OrientationName {
    Auto,
    Landscape,
    Portrait,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum ColorName {
    Color,
    Monochrome,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegionRequest {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

/// 객체만 구조체로 읽는다. serde는 순서가 맞는 배열도 받아 준다.
fn object<T: serde::de::DeserializeOwned>(value: Value) -> serde_json::Result<T> {
    use serde::de::Error;
    if value.is_object() { serde_json::from_value(value) } else { Err(Error::custom("객체가 아닙니다")) }
}

/// 키가 있으면 `null`도 값으로 읽어 형식 오류를 숨기지 않는다.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

struct Haptic {
    id: u64,
    kind: &'static str,
    time_ns: i64,
}

/// 돌출 결과. 실패도 결과이므로 같은 입력으로 다시 계산하지 않는다.
struct Solid {
    revision: u64,
    result: Result<Model, ApiError>,
}

/// 메시와, 만들 때 한 번만 재는 값. HUD 조회와 시점 변경은 메시를 다시 순회하지 않는다.
struct Model {
    mesh: Mesh,
    bounds: (DVec3, DVec3),
    summary: SolidSummary,
}

/// HUD의 `solidSummary`. 치수는 월드 축 기준이다.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct SolidSummary {
    width_mm: f64,
    depth_mm: f64,
    height_mm: f64,
    volume_mm3: f64,
    triangle_count: usize,
}

impl Model {
    fn new(mesh: Mesh, volume_mm3: f64) -> Self {
        let bounds = mesh.bounds().unwrap_or_default();
        let size = bounds.1 - bounds.0;
        let summary = SolidSummary {
            width_mm: size.x,
            depth_mm: size.y,
            height_mm: size.z,
            volume_mm3,
            triangle_count: mesh.triangles().len(),
        };
        Self { mesh, bounds, summary }
    }
}

/// (문서, 이력 위치). 같으면 도면의 내용도 같다.
type DocumentKey = (u64, u64);

/// 돌출을 계산하는 목적. 2D 채움은 장식이라 비용이 크면 생략한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SolidUse {
    PlanFill,
    /// 3D 보기, 맞춤과 STL 내보내기.
    Model,
}

/// 돌출을 계산한 횟수.
#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ExtrudeCalls {
    whole: usize,
    selection: usize,
}

pub struct Session {
    /// 프로세스에서 하나뿐인 번호. 새 세션의 리비전이 이전 세션과 겹쳐도 구분한다.
    id: u64,
    editor: Editor,
    mode: Mode,
    tool: Tool,
    /// 3D로 들어가기 전 2D 도구. 복귀할 때 되살린다.
    plan_tool: Tool,
    snaps: SnapSettings,
    viewport: Vec2,
    density: f64,
    /// 상하 도구 막대가 표면 위에 겹치는지. 태블릿 3열 배치에서는 막대가 표면 밖에 있다.
    bars_overlay: bool,
    /// 2D와 3D가 함께 쓰는 격자 표시. 문서가 아니라 화면 설정이라 도면을 바꿔도 유지한다.
    show_grid: bool,
    fitted: bool,
    camera_3d: Option<Camera3D>,
    view_preset: Option<dodo_core::ViewPreset>,
    /// 도면 전체의 돌출. 선택과 무관하다.
    whole_solid: Option<(DocumentKey, Solid)>,
    /// 전체가 유효한 단면이 아닐 때 선택만 돌출한 결과. `whole_solid`와 같은 문서에서만 쓴다.
    selected_solid: Option<(Vec<EntityId>, Solid)>,
    #[cfg(test)]
    extrude_calls: ExtrudeCalls,
    summary: RefCell<Option<summary::Cache>>,
    gesture: Gesture,
    offset: PointerOffset,
    aim: Option<Aim>,
    hover: Option<EntityId>,
    selection_box: Option<SelectionBox>,
    loupe: Option<Loupe>,
    /// 진행 중인 명령의 확정점.
    points: Vec<Vec2>,
    /// 진행 중인 명령이 고른 형상과 위치.
    picks: Vec<(EntityId, Vec2)>,
    /// 문자를 놓을 자리. 있으면 화면이 문자 입력창을 연다.
    text_prompt: Option<Vec2>,
    /// 배율 드래그를 시작한 점.
    scale_start: Option<Vec2>,
    pdf: PdfCapture,
    length: Option<f64>,
    angle_lock: Option<f64>,
    last_edit: Option<LastEdit>,
    measure: Option<Value>,
    haptic: Option<Haptic>,
    last_error: Option<(u64, ApiError)>,
    warnings: Vec<String>,
    /// 문서를 통째로 바꿀 때마다 증가해 이전 문서의 이력 위치와 구분한다.
    document_serial: u64,
    revision: u64,
    /// (마지막으로 본 문서 상태, 리비전). 레이어와 객체 수는 이력을 거쳐야만 바뀌므로 문서 상태만 비교한다.
    layers_seen: Cell<(DocumentKey, u64)>,
    counter: u64,
    now_ns: i64,
    last_height_ns: Option<i64>,
    render_needed: bool,
}

impl Session {
    pub fn new(density: f64) -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(1);
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            editor: Editor::new(sample::bracket()),
            mode: Mode::Plan,
            tool: Tool::Select,
            plan_tool: Tool::Select,
            snaps: SnapSettings::default(),
            viewport: Vec2::ZERO,
            density: if density.is_finite() && density > 0.0 { density } else { 1.0 },
            bars_overlay: true,
            show_grid: true,
            fitted: false,
            camera_3d: None,
            view_preset: None,
            whole_solid: None,
            selected_solid: None,
            #[cfg(test)]
            extrude_calls: ExtrudeCalls::default(),
            summary: RefCell::default(),
            gesture: Gesture::Idle,
            offset: PointerOffset::default(),
            aim: None,
            hover: None,
            selection_box: None,
            loupe: None,
            points: vec![],
            picks: vec![],
            text_prompt: None,
            scale_start: None,
            pdf: PdfCapture::default(),
            length: None,
            angle_lock: None,
            last_edit: None,
            measure: None,
            haptic: None,
            last_error: None,
            warnings: vec![],
            document_serial: 1,
            revision: 1,
            layers_seen: Cell::new(((1, 0), 1)),
            counter: 0,
            now_ns: 0,
            last_height_ns: None,
            render_needed: true,
        }
    }

    // ── 상태 조회 ──────────────────────────────────────────────

    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// 레이어 목록이나 객체 수가 달라졌을 수 있을 때만 증가한다. 커서·선택·시점은 올리지 않는다.
    pub fn layers_revision(&self) -> u64 {
        let (seen, revision) = self.layers_seen.get();
        let key = self.document_key();
        if key == seen {
            return revision;
        }
        self.layers_seen.set((key, revision + 1));
        revision + 1
    }
    /// 지금 모드에서 HUD가 보여 줄 모델의 번호. 모델이 없으면 `None`이다.
    pub fn solid_revision(&self) -> Option<u64> {
        self.computed_solid(SolidUse::Model).map(|s| s.revision)
    }
    /// 3D에서 문서가 바뀌었으면 HUD를 만들기 전에 모델을 맞춘다. 같은 문서면 비교만 한다.
    pub fn sync_model(&mut self) {
        if self.mode == Mode::Solid {
            self.compute_solid(SolidUse::Model);
        }
    }
    pub fn doc(&self) -> &Document {
        self.editor.doc()
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }
    pub fn take_render_request(&mut self) -> bool {
        std::mem::take(&mut self.render_needed)
    }
    pub fn request_render(&mut self) {
        self.render_needed = true;
    }
    fn touch(&mut self) {
        self.revision += 1;
        self.render_needed = true;
    }
    fn next_id(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }
    fn buzz(&mut self, kind: &'static str) {
        let id = self.next_id();
        self.haptic = Some(Haptic { id, kind, time_ns: self.now_ns });
    }

    /// 명령 결과를 HUD 오류·햅틱에 반영한다.
    pub fn finish(&mut self, result: ApiResult) -> ApiResult {
        match &result {
            Ok(()) => self.last_error = None,
            Err(e) => {
                let id = self.next_id();
                self.last_error = Some((id, e.clone()));
                self.buzz("reject");
            }
        }
        self.layers_revision();
        self.sync_model();
        self.touch();
        result
    }

    // ── 화면 ──────────────────────────────────────────────────

    pub fn set_viewport(&mut self, width: u32, height: u32, density: f64) {
        self.viewport = Vec2::new(f64::from(width), f64::from(height));
        if density.is_finite() && density > 0.0 {
            self.density = density;
        }
        if !self.fitted && width > 0 && height > 0 {
            self.fit_plan();
        }
        self.reset_pointer();
        self.touch();
    }

    /// 상하 도구 막대나 하단 HUD를 뺀 가시 영역에 도면을 맞춘다.
    fn fit_plan(&mut self) {
        let height_dp = self.viewport.y / self.density;
        let (top, bottom) = match self.bars_overlay {
            false => (0.0, 60.0),
            true if height_dp < 480.0 => (56.0, 128.0),
            true => (64.0, 148.0),
        };
        let bars = Vec2::new(0.0, ((top + bottom) * self.density).min(self.viewport.y * 0.6));
        let mut camera = self.doc().fit_camera(self.viewport - bars, 28.0 * self.density);
        camera.center.y += (top - bottom) * 0.5 * self.density / camera.px_per_mm;
        *self.editor.camera_mut() = camera;
        self.fitted = self.viewport.min_element() > 0.0;
    }

    fn aspect(&self) -> f64 {
        if self.viewport.y > 0.0 { self.viewport.x / self.viewport.y } else { 1.0 }
    }

    fn fit(&mut self) {
        match self.mode {
            Mode::Plan => self.fit_plan(),
            // 보던 방향은 유지하고 중심과 거리만 다시 맞춘다. 모델이 없으면 시점도 그대로 둔다.
            Mode::Solid => {
                if let Ok(fitted) = self.fitted_camera_3d() {
                    self.camera_3d = Some(match self.camera_3d {
                        Some(c) => fitted.facing((c.yaw, c.pitch)),
                        None => fitted,
                    });
                }
            }
        }
    }

    /// 현재 모델을 등각으로 맞춘 시점.
    fn fitted_camera_3d(&mut self) -> ApiResult<Camera3D> {
        let aspect = self.aspect();
        match &self.model().result {
            Ok(m) => Ok(Camera3D::fit(m.bounds.0, m.bounds.1, aspect)),
            Err(e) => Err(e.clone()),
        }
    }

    fn ensure_camera_3d(&mut self) {
        if self.camera_3d.is_none() {
            self.camera_3d = self.fitted_camera_3d().ok();
        }
    }

    fn world(&self, px: Vec2) -> Vec2 {
        self.doc().camera.screen_to_world(px, self.viewport)
    }
    /// dp를 현재 배율의 mm로 바꾼다.
    fn mm(&self, dp: f64) -> f64 {
        dp * self.density / self.doc().camera.px_per_mm
    }

    fn document_key(&self) -> DocumentKey {
        (self.document_serial, self.editor.history().position())
    }

    /// 도면 전체를 돌출한다. 열린 선 등으로 전체가 유효하지 않으면 선택한 형상만 시도한다.
    ///
    /// 전체는 문서가 바뀔 때만 다시 계산하고 선택은 전체가 실패했을 때만 본다.
    fn compute_solid(&mut self, purpose: SolidUse) {
        let key = self.document_key();
        if self.whole_solid.as_ref().is_none_or(|(k, _)| *k != key) {
            self.selected_solid = None;
            let whole = self.extrude(None);
            self.whole_solid = Some((key, whole));
        }
        let Some((_, Solid { result: Err(whole), .. })) = &self.whole_solid else { return };
        let selection = self.editor.selection();
        if !Self::tries_selection(purpose, selection.len())
            || self.selected_solid.as_ref().is_some_and(|(ids, _)| ids == selection)
        {
            return;
        }
        let (error, ids) = (whole.clone(), selection.to_vec());
        let mut solid = self.extrude(Some(&ids));
        // 선택도 단면이 아니면 도면 전체가 안 되는 이유를 알린다.
        solid.result = solid.result.map_err(|_| error);
        self.selected_solid = Some((ids, solid));
    }

    fn tries_selection(purpose: SolidUse, count: usize) -> bool {
        count > 0 && (purpose == SolidUse::Model || count <= MAX_PLAN_FILL_SELECTION)
    }

    fn extrude(&mut self, only: Option<&[EntityId]>) -> Solid {
        #[cfg(test)]
        match only {
            None => self.extrude_calls.whole += 1,
            Some(_) => self.extrude_calls.selection += 1,
        }
        // 모델은 게시하기 전에도 만들므로, 여기서 멈춰도 세션과 렌더 스레드는 살아 있어야 한다.
        let doc = self.editor.doc();
        let result = catch_unwind(AssertUnwindSafe(|| extrude::measured_document(doc, only)))
            .unwrap_or_else(|_| Err(CadError::InvalidProfile("단면을 돌출하지 못했습니다".into())))
            .map(|(mesh, volume)| Model::new(mesh, volume))
            .map_err(ApiError::from);
        Solid { revision: self.next_id(), result }
    }

    /// 지금 문서와 선택으로 이미 계산한 결과. 낡았거나 `purpose`에서 생략하는 결과는 돌려주지 않는다.
    fn computed_solid(&self, purpose: SolidUse) -> Option<&Solid> {
        let (_, whole) = self.whole_solid.as_ref().filter(|(k, _)| *k == self.document_key())?;
        let selection = self.editor.selection();
        if whole.result.is_ok() || selection.is_empty() {
            return Some(whole);
        }
        let (_, selected) = self.selected_solid.as_ref().filter(|(ids, _)| ids == selection)?;
        Self::tries_selection(purpose, selection.len()).then_some(selected)
    }

    /// 3D로 보거나 내보낼 모델. 선택 수를 제한하지 않는다.
    fn model(&mut self) -> &Solid {
        self.compute_solid(SolidUse::Model);
        self.computed_solid(SolidUse::Model).expect("바로 위에서 계산했다")
    }

    /// 현재 상태를 렌더할 장면을 만들어 넘긴다.
    pub fn with_frame<R>(&mut self, draw: impl FnOnce(&Frame) -> R) -> R {
        match self.mode {
            Mode::Plan => {
                let fills = self.doc().entities().len() <= MAX_PLAN_FILL_ENTITIES;
                if fills {
                    self.compute_solid(SolidUse::PlanFill);
                }
                let overlay = self.overlay();
                let doc = self.editor.doc();
                draw(&Frame::Plan(Scene2D {
                    doc,
                    camera: doc.camera,
                    selection: self.editor.selection(),
                    overlay: &overlay,
                    profile: self
                        .computed_solid(SolidUse::PlanFill)
                        .filter(|_| fills)
                        .and_then(|s| s.result.as_ref().ok())
                        .map(|m| &m.mesh),
                    show_grid: self.show_grid,
                    density: self.density,
                }))
            }
            Mode::Solid => {
                self.ensure_camera_3d();
                let camera = self.camera_3d;
                let (density, grid_step_mm, show_grid) = (self.density, self.doc().grid_step_mm(), self.show_grid);
                let solid = self.model();
                match (&solid.result, camera) {
                    (Ok(model), Some(camera)) => draw(&Frame::Solid(Scene3D {
                        mesh: &model.mesh,
                        mesh_revision: solid.revision,
                        camera,
                        grid_step_mm,
                        show_grid,
                        density,
                    })),
                    _ => draw(&Frame::Empty),
                }
            }
        }
    }

    /// 프레임 시각을 알려 정지 시간으로 여는 루페를 갱신한다.
    pub fn tick(&mut self, frame_ns: i64) {
        self.now_ns = self.now_ns.max(frame_ns);
        self.update_loupe();
    }

    // ── 명령 ──────────────────────────────────────────────────

    pub fn set_tool(&mut self, name: &str) -> ApiResult {
        let tool = Tool::parse(name)
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidEvent, format!("알 수 없는 도구입니다: {name}")))?;
        let finished = self.finish_polyline();
        self.reset_command();
        finished?;
        if tool == Tool::Fit {
            self.fit();
            return Ok(());
        }
        if tool == Tool::Delete && !self.editor.selection().is_empty() {
            let ids = self.editor.selection().to_vec();
            self.editor.execute(Command::Delete { ids })?;
            self.tool = Tool::Select;
            self.buzz("delete");
            return Ok(());
        }
        // 같은 도구를 다시 골라도 처음부터 지정한다.
        self.pdf = PdfCapture::default();
        if tool == Tool::PdfArea && self.tool != Tool::PdfArea && self.mode == Mode::Plan {
            self.plan_tool = self.tool;
        }
        if tool.is_solid() != (self.mode == Mode::Solid) {
            self.switch_mode(if tool.is_solid() { Mode::Solid } else { Mode::Plan });
        }
        // 선택 도구를 다시 고르면 선택을 해제한다(뒤로 가기의 '선택 해제' 단계).
        if tool.draws() || (tool == Tool::Select && self.tool == Tool::Select) {
            self.editor.select([]);
        }
        if self.tool != tool {
            self.tool = tool;
            self.buzz("tool");
        }
        if self.mode == Mode::Solid {
            self.model().result.as_ref().map(|_| ()).map_err(Clone::clone)?;
        }
        if tool.needs_selection() && self.editor.selection().is_empty() {
            return Err(ApiError::new(ErrorCode::NotFound, "먼저 형상을 선택하세요"));
        }
        Ok(())
    }

    /// `barsOverlay`·`barsOutside`는 계약의 `2d|3d`에 더한 확장이다. 모드는 그대로 두고 막대의 배치만 알린다.
    pub fn set_view_mode(&mut self, name: &str) -> ApiResult {
        let mode = match name {
            "barsOverlay" | "barsOutside" => {
                self.bars_overlay = name == "barsOverlay";
                return Ok(());
            }
            "2d" => Mode::Plan,
            "3d" => Mode::Solid,
            _ => return Err(ApiError::new(ErrorCode::InvalidEvent, format!("알 수 없는 보기입니다: {name}"))),
        };
        if mode == self.mode {
            return Ok(());
        }
        let finished = self.finish_polyline();
        self.reset_command();
        self.pdf = PdfCapture::default();
        self.switch_mode(mode);
        self.tool = if mode == Mode::Solid { Tool::Orbit } else { self.plan_tool };
        finished?;
        if mode == Mode::Solid {
            self.model().result.as_ref().map(|_| ()).map_err(Clone::clone)?;
        }
        Ok(())
    }

    fn switch_mode(&mut self, mode: Mode) {
        // 영역 지정은 되살릴 도구가 아니다. 들어올 때 기억한 도구를 그대로 둔다.
        if mode == Mode::Solid && self.tool != Tool::PdfArea {
            self.plan_tool = self.tool;
        }
        self.mode = mode;
    }

    pub fn toggle_snap(&mut self, name: &str, enabled: bool) -> ApiResult {
        let kind = SnapKind::parse(name)
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidEvent, format!("알 수 없는 스냅입니다: {name}")))?;
        self.snaps.set(kind, enabled);
        Ok(())
    }

    pub fn undo(&mut self) -> ApiResult {
        self.reset_command();
        self.last_height_ns = None;
        self.editor.undo();
        self.layers_revision();
        Ok(())
    }

    pub fn redo(&mut self) -> ApiResult {
        self.reset_command();
        self.last_height_ns = None;
        self.editor.redo();
        self.layers_revision();
        Ok(())
    }

    /// `active`는 계약의 `visible|locked`에 더한 확장이다. 켜기만 지원한다.
    pub fn toggle_layer(&mut self, id: i64, property: &str, enabled: bool) -> ApiResult<bool> {
        let layer = layer_id(id)?;
        let command = match property {
            "visible" => Command::SetLayerVisible { layer, visible: enabled },
            "locked" => Command::SetLayerLocked { layer, locked: enabled },
            "active" if enabled => Command::SetActiveLayer { layer },
            _ => {
                return Err(ApiError {
                    code: ErrorCode::InvalidEvent,
                    message: format!("알 수 없는 레이어 속성입니다: {property}"),
                    field: Some("property".into()),
                });
            }
        };
        let before = self.editor.history().position();
        self.editor.execute(command)?;
        self.layers_revision();
        self.reset_command();
        Ok(self.editor.history().position() != before)
    }

    /// 새 레이어를 만들고 활성화한다.
    pub fn add_layer(&mut self, name: &str, color_hex: &str) -> ApiResult<bool> {
        parse_hex(color_hex).ok_or_else(|| ApiError::field("colorHex", "색상은 #RRGGBB 형식이어야 합니다"))?;
        self.editor.add_layer(name, color_hex).map_err(|e| ApiError { field: Some("name".into()), ..e.into() })?;
        self.layers_revision();
        self.reset_command();
        self.buzz("confirm");
        Ok(true)
    }

    /// 레이어를 지우고 소속 형상을 남은 레이어로 옮긴다.
    pub fn delete_layer(&mut self, id: i64) -> ApiResult<bool> {
        let layer = layer_id(id)?;
        self.editor.delete_layer(layer).map_err(|e| ApiError { field: Some("layerId".into()), ..e.into() })?;
        self.layers_revision();
        self.reset_command();
        self.buzz("delete");
        Ok(true)
    }

    /// 스냅과 2D·3D 격자가 함께 쓰는 간격을 바꾼다. 진행 중인 명령은 유지하고 스냅 후보만 비운다.
    pub fn set_grid_step(&mut self, mm: f64) -> ApiResult<bool> {
        let changed =
            self.editor.set_grid_step(mm).map_err(|e| ApiError { field: Some("stepMm".into()), ..e.into() })?;
        if changed {
            self.reset_pointer();
            self.buzz("tool");
        }
        Ok(changed)
    }

    /// 지정해 둔 자리에 문자를 놓는다. 실패하면 자리를 유지해 다시 입력할 수 있게 한다.
    pub fn submit_text(&mut self, content: &str, height_mm: f64, rotation_deg: f64) -> ApiResult {
        let position = self
            .text_prompt
            .ok_or_else(|| ApiError::new(ErrorCode::InvalidEvent, "문자를 놓을 위치를 먼저 지정하세요"))?;
        if content.trim().is_empty() {
            return Err(ApiError::field("content", "내용을 입력하세요"));
        }
        if !(height_mm.is_finite() && height_mm > 0.0) {
            return Err(ApiError::field("heightMm", "글자 높이는 양수여야 합니다"));
        }
        if !rotation_deg.is_finite() {
            return Err(ApiError::field("rotationDeg", "회전 각도를 확인하세요"));
        }
        let content = content.replace("\r\n", "\n").replace('\r', "\n");
        self.draw(None, Geometry::Text { position, height: height_mm, rotation: rotation_deg.to_radians(), content })?;
        self.text_prompt = None;
        Ok(())
    }

    fn reset_command(&mut self) {
        self.points.clear();
        self.picks.clear();
        self.text_prompt = None;
        self.length = None;
        self.angle_lock = None;
        self.last_edit = None;
        self.measure = None;
        self.reset_pointer();
    }

    fn reset_pointer(&mut self) {
        self.aim = None;
        self.scale_start = None;
        self.hover = None;
        self.selection_box = None;
        self.pdf.drag = None;
        self.loupe = None;
        if self.gesture != Gesture::Idle {
            self.gesture = Gesture::Blocked;
        }
    }

    // ── 파일 ──────────────────────────────────────────────────

    fn open(&mut self, doc: Document, keep_camera: bool) {
        self.editor = Editor::new(doc);
        self.document_serial += 1;
        self.layers_revision();
        self.reset_command();
        self.pdf = PdfCapture::default();
        self.camera_3d = None;
        self.view_preset = None;
        self.whole_solid = None;
        self.selected_solid = None;
        self.last_height_ns = None;
        self.fitted = keep_camera;
        if !keep_camera && self.viewport.min_element() > 0.0 {
            self.fit_plan();
        }
        if self.mode == Mode::Solid || self.tool == Tool::PdfArea {
            self.mode = Mode::Plan;
            self.tool = Tool::Select;
        }
    }

    pub fn import_dxf(&mut self, data: &[u8]) -> ApiResult {
        let (mut doc, warnings) = dxf_io::import(data, "DXF 도면")?;
        // DXF에는 간격이 없으므로 쓰던 값을 이어 간다.
        doc.set_grid_step(self.doc().grid_step_mm())?;
        self.open(doc, false);
        self.warnings = warnings;
        Ok(())
    }
    pub fn import_dwg(&mut self, data: &[u8]) -> ApiResult {
        let (mut doc, warnings) = dwg_io::import(data, "DWG 도면")?;
        // DWG의 화면 격자는 도면 단위와 무관하므로 쓰던 간격을 이어 간다.
        doc.set_grid_step(self.doc().grid_step_mm())?;
        self.open(doc, false);
        self.warnings = warnings;
        Ok(())
    }
    pub fn export_dxf(&mut self) -> ApiResult<Vec<u8>> {
        let (bytes, warnings) = dxf_io::export(self.doc())?;
        self.warnings = warnings;
        Ok(bytes)
    }
    pub fn export_stl(&mut self) -> ApiResult<Vec<u8>> {
        let bytes = self.model().result.as_ref().map(|m| stl::to_binary(&m.mesh)).map_err(Clone::clone)?;
        self.warnings = vec!["STL에는 단위 정보가 없습니다. 좌표는 mm입니다".into()];
        Ok(bytes)
    }
    pub fn export_pdf(&mut self) -> ApiResult<Vec<u8>> {
        let (bytes, warnings) = pdf_io::export(self.doc())?;
        self.warnings = warnings;
        Ok(bytes)
    }
    /// 범위·방향·도면틀·색을 JSON으로 받아 PDF로 내보낸다. 잘못된 값을 세션 값이나 기본값으로 대신하지 않는다.
    pub fn export_pdf_with_options(&mut self, options_json: &str) -> ApiResult<Vec<u8>> {
        let invalid = |e: serde_json::Error| {
            ApiError::new(ErrorCode::InvalidEvent, format!("PDF 출력 설정이 올바르지 않습니다: {e}"))
        };
        let request: PdfRequest = serde_json::from_str(options_json).and_then(object).map_err(invalid)?;
        let scope = match (request.scope, request.region) {
            (ScopeName::All, _) => PdfScope::All,
            (ScopeName::Selection, _) => PdfScope::Selection(self.editor.selection().to_vec()),
            (ScopeName::Region, Some(value)) => {
                let r: RegionRequest = object(value).map_err(invalid)?;
                PdfScope::Region(Aabb { min: Vec2::new(r.min_x, r.min_y), max: Vec2::new(r.max_x, r.max_y) })
            }
            (ScopeName::Region, None) => PdfScope::Region(
                self.pdf.region.ok_or_else(|| ApiError::field("region", "PDF로 내보낼 영역을 먼저 지정하세요"))?,
            ),
        };
        let options = PdfOptions {
            title: request.title,
            scope,
            orientation: match request.orientation {
                OrientationName::Auto => PdfOrientation::Auto,
                OrientationName::Landscape => PdfOrientation::Landscape,
                OrientationName::Portrait => PdfOrientation::Portrait,
            },
            show_frame: request.show_frame,
            monochrome: matches!(request.color_mode, ColorName::Monochrome),
        };
        let (bytes, warnings) = pdf_io::export_with_options(self.doc(), &options)?;
        self.warnings = warnings;
        Ok(bytes)
    }
    pub fn export_document(&mut self) -> ApiResult<Vec<u8>> {
        Ok(json_io::save(self.doc())?)
    }
    pub fn import_document(&mut self, data: &[u8]) -> ApiResult {
        let doc = json_io::load(data)?;
        // 저장된 배율은 다른 화면 크기에서 만든 것일 수 있어 도면이 보일 때만 유지한다.
        let visible = self.viewport.min_element() > 0.0
            && doc.bounds().is_some_and(|b| b.intersects(doc.camera.visible_area(self.viewport, 0.0)));
        self.open(doc, visible);
        self.warnings.clear();
        Ok(())
    }

    // ── 터치 ──────────────────────────────────────────────────

    pub fn touch_event(&mut self, e: &TouchEvent) -> ApiResult {
        self.now_ns = self.now_ns.max(e.time_ns);
        // 펜을 쓰는 동안 손바닥과 손가락은 무시한다.
        let pen_down = matches!(self.gesture, Gesture::Press { pen: true, .. } | Gesture::ButtonDrag { .. });
        let find = |id: i32| e.pointers.iter().find(|p| p.id == id);
        // 획 도중 탐색 버튼을 누르면 미확정 획을 버리고 탐색으로 바꾼다.
        if let Gesture::Press { id, .. } = self.gesture
            && matches!(e.action, Action::Move | Action::PointerUp | Action::Up)
            && let Some(p) = find(id).filter(|p| e.navigates(p))
        {
            self.begin(p, e);
        }
        let changed = find(e.changed_id);
        match e.action {
            Action::Down => {
                self.gesture = Gesture::Idle;
                if let Some(p) = changed.or(e.pointers.first()) {
                    self.begin(p, e);
                }
            }
            Action::PointerDown => match changed {
                Some(p) if p.tool.is_pen() => {
                    self.cancel_transient();
                    self.begin(p, e);
                }
                _ if pen_down => {}
                _ => {
                    self.cancel_transient();
                    self.gesture = navigation(&e.pointers).unwrap_or(Gesture::Blocked);
                }
            },
            Action::Move => match self.gesture {
                Gesture::Press { id, .. } => {
                    if let Some(p) = find(id) {
                        self.drag(p, e.time_ns);
                    }
                }
                Gesture::Navigate { .. } => self.navigate(&e.pointers),
                Gesture::ButtonDrag { id, last } => {
                    if let Some(p) = find(id) {
                        let px = Vec2::new(p.x_px, p.y_px);
                        self.gesture = Gesture::ButtonDrag { id, last: px };
                        if e.navigates(p) {
                            self.pan_or_orbit(px - last);
                        }
                    }
                }
                Gesture::Idle | Gesture::Blocked => {}
            },
            Action::PointerUp | Action::Up => {
                let mut result = Ok(());
                if let Gesture::Press { id, .. } = self.gesture {
                    if id == e.changed_id || e.action == Action::Up {
                        if let Some(p) = find(id) {
                            result = self.release(p, e.time_ns);
                        }
                        self.gesture = Gesture::Blocked;
                    }
                } else if !matches!(self.gesture, Gesture::ButtonDrag { id, .. } if id != e.changed_id) {
                    self.gesture = Gesture::Blocked;
                }
                if e.action == Action::Up {
                    self.gesture = Gesture::Idle;
                }
                return result;
            }
            Action::Cancel => {
                self.cancel_transient();
                self.gesture = Gesture::Idle;
            }
            Action::Hover => {
                if self.gesture == Gesture::Idle
                    && self.mode == Mode::Plan
                    && self.tool != Tool::PdfArea
                    && let Some(p) = e.pointers.first().filter(|p| p.tool.is_precise())
                {
                    self.aim_at(p, e.time_ns);
                }
            }
            Action::Scroll => {
                if let Some(p) = e.pointers.first() {
                    self.scroll(p, e.scroll_y, e.time_ns);
                }
            }
        }
        Ok(())
    }

    /// 누른 버튼에 따라 획이나 버튼 탐색을 시작한다.
    fn begin(&mut self, p: &Pointer, e: &TouchEvent) {
        if e.navigates(p) {
            self.cancel_transient();
            self.gesture = Gesture::ButtonDrag { id: p.id, last: Vec2::new(p.x_px, p.y_px) };
        } else {
            self.press(p, e.time_ns);
        }
    }

    fn pan_or_orbit(&mut self, delta: Vec2) {
        match self.mode {
            Mode::Plan => self.editor.camera_mut().pan_px(delta),
            Mode::Solid => self.orbit_px(delta),
        }
    }

    fn orbit_px(&mut self, delta: Vec2) {
        if let Some(c) = &mut self.camera_3d {
            let d = delta / self.density;
            if delta != Vec2::ZERO {
                self.view_preset = None;
            }
            c.orbit(-d.x * 0.012, d.y * 0.01);
        }
    }

    /// 커서 아래의 점을 고정한 채 확대·축소한다. 획 도중에는 시작점이 어긋나지 않게 무시한다.
    fn scroll(&mut self, p: &Pointer, amount: f64, time_ns: i64) {
        if amount == 0.0 || self.viewport.min_element() <= 0.0 || matches!(self.gesture, Gesture::Press { .. }) {
            return;
        }
        let px = Vec2::new(p.x_px, p.y_px);
        // 지수가 넘쳐도 카메라의 배율 한계까지는 움직이게 한다.
        let factor = (SCROLL_ZOOM * amount).clamp(-50.0, 50.0).exp();
        let viewport = self.viewport;
        match self.mode {
            Mode::Plan => {
                self.editor.camera_mut().zoom_at(px, factor, viewport);
                // 스냅 반경은 화면 거리라 배율이 바뀌면 후보도 다시 찾는다.
                if self.aim.is_some() && p.tool.is_precise() {
                    self.aim_at(p, time_ns);
                }
            }
            Mode::Solid => {
                self.ensure_camera_3d();
                if let Some(c) = &mut self.camera_3d {
                    c.zoom_at(px, factor, viewport);
                }
            }
        }
    }

    /// 확정하지 않은 입력만 버린다. 이미 찍은 점은 유지한다.
    fn cancel_transient(&mut self) {
        self.aim = None;
        self.scale_start = None;
        self.hover = None;
        self.selection_box = None;
        self.pdf.drag = None;
        self.loupe = None;
    }

    fn press(&mut self, p: &Pointer, time_ns: i64) {
        let px = Vec2::new(p.x_px, p.y_px);
        self.gesture = Gesture::Press { id: p.id, start: px, last: px, moved: false, pen: p.tool.is_pen() };
        self.last_edit = None;
        if self.mode == Mode::Plan && !matches!(self.tool, Tool::Select | Tool::PdfArea) {
            self.aim_at(p, time_ns);
            if let (Tool::Scale, Some(&base), Some(a)) = (self.tool, self.points.last(), self.aim) {
                // 기준점을 눌렀는데 가까운 형상에 스냅된 경우도 시작점으로 보지 않는다.
                let near = [a.point, self.world(a.px)].iter().any(|p| self.near_px(*p, base, SCALE_START_DP));
                self.scale_start = (!near).then_some(a.point);
            }
        }
    }

    fn drag(&mut self, p: &Pointer, time_ns: i64) {
        let px = Vec2::new(p.x_px, p.y_px);
        let Gesture::Press { id, start, last, mut moved, pen } = self.gesture else { return };
        moved |= px.distance(start) > SLOP_DP * self.density;
        self.gesture = Gesture::Press { id, start, last: px, moved, pen };
        match (self.mode, self.tool) {
            (Mode::Solid, _) => self.orbit_px(px - last),
            (Mode::Plan, Tool::Select) => {
                self.selection_box = moved.then(|| SelectionBox {
                    start_px: start,
                    end_px: px,
                    mode: BoxMode::from_drag(start.x, px.x),
                });
            }
            // 영역을 확정한 뒤의 한 손가락 드래그는 화면만 옮긴다.
            (Mode::Plan, Tool::PdfArea) if self.pdf.region.is_some() => {
                if moved {
                    self.editor.camera_mut().pan_px(px - last);
                }
            }
            (Mode::Plan, Tool::PdfArea) => {
                let from = self.pdf.corner.unwrap_or_else(|| self.world(start));
                self.pdf.drag = moved.then(|| (from, self.world(px)));
            }
            _ => self.aim_at(p, time_ns),
        }
    }

    /// 뗀 자리로 영역을 확정하거나 첫 모서리를 찍는다.
    fn release_pdf_area(&mut self, px: Vec2) -> ApiResult {
        if self.pdf.region.is_some() {
            return Ok(());
        }
        let p = self.world(px);
        let Some((a, b)) = self.pdf.drag.or(self.pdf.corner.map(|c| (c, p))) else {
            self.pdf.corner = Some(p);
            self.buzz("confirm");
            return Ok(());
        };
        self.pdf = PdfCapture::default();
        let region = Aabb::from_points([a, b]);
        let size = region.size();
        if !(size.is_finite() && size.min_element() > MIN_PDF_REGION_MM) {
            return Err(ApiError::field("region", "영역이 너무 작습니다. 더 넓게 지정하세요"));
        }
        self.pdf.region = Some(region);
        self.buzz("confirm");
        Ok(())
    }

    fn release(&mut self, p: &Pointer, time_ns: i64) -> ApiResult {
        let px = Vec2::new(p.x_px, p.y_px);
        let result = match (self.mode, self.tool) {
            (Mode::Solid, _) => Ok(()),
            (Mode::Plan, Tool::Select) => {
                self.drag(p, time_ns);
                match self.selection_box {
                    Some(b) => {
                        let ids = self.doc().box_select(self.world(b.start_px), self.world(b.end_px), b.mode);
                        self.editor.select(ids);
                    }
                    None => match self.doc().hit_test(self.world(px), self.mm(PICK_DP)) {
                        Some(id) => self.editor.toggle_selected(id),
                        None => self.editor.select([]),
                    },
                }
                Ok(())
            }
            (Mode::Plan, Tool::PdfArea) => {
                self.drag(p, time_ns);
                self.release_pdf_area(px)
            }
            _ => {
                self.aim_at(p, time_ns);
                // 끌지 않고 뗀 탭은 배율 1의 드래그가 아니라 수치 입력 안내로 이어진다.
                if !matches!(self.gesture, Gesture::Press { moved: true, .. }) {
                    self.scale_start = None;
                }
                match self.aim {
                    Some(a) => self.commit(a.point),
                    None => Ok(()),
                }
            }
        };
        self.cancel_transient();
        result
    }

    fn navigate(&mut self, pointers: &[Pointer]) {
        let (Gesture::Navigate { mid, distance, angle }, Some(next)) = (self.gesture, navigation(pointers)) else {
            return;
        };
        let Gesture::Navigate { mid: m, distance: d, angle: a } = next else { return };
        let factor = if distance > 1.0 && d > 1.0 { d / distance } else { 1.0 };
        let viewport = self.viewport;
        match self.mode {
            Mode::Plan => {
                let c = self.editor.camera_mut();
                c.pan_px(m - mid);
                c.zoom_at(m, factor, viewport);
            }
            Mode::Solid => {
                if let Some(c) = &mut self.camera_3d {
                    c.pan_px(m - mid, viewport.y);
                    c.zoom(factor);
                    let twist = norm_angle(a - angle + std::f64::consts::PI) - std::f64::consts::PI;
                    if twist != 0.0 {
                        self.view_preset = None;
                        c.orbit(twist, 0.0);
                    }
                }
            }
        }
        self.gesture = next;
    }

    /// 포인터 위치에서 스냅·구속을 적용한 조준점을 갱신한다. 손가락 오프셋은 여기서만 적용한다.
    fn aim_at(&mut self, p: &Pointer, time_ns: i64) {
        let raw = Vec2::new(p.x_px, p.y_px);
        let precise = p.tool.is_precise();
        let px = if precise { raw } else { self.offset.apply(raw, self.density) };
        let cursor = self.world(px);
        let previous = self.aim;
        let mut aim = Aim {
            px,
            touch_px: (!precise).then_some(raw),
            point: cursor,
            snap: None,
            candidates: 0,
            still_since_ns: match previous {
                Some(a) if a.px.distance(px) <= 2.0 * self.density => a.still_since_ns,
                _ => time_ns,
            },
        };
        if !self.tool.takes_points() || self.picks_target() {
            self.hover = self.doc().hit_test(cursor, self.mm(PICK_DP));
        } else if let (Some(angle), Some(&from)) = (self.angle_lock, self.points.last()) {
            let dir = unit(angle);
            aim.point = from + dir * (cursor - from).dot(dir);
        } else {
            let result = self.doc().snap(
                &self.snaps,
                &SnapQuery {
                    cursor,
                    reference: self.points.last().copied(),
                    px_per_mm: self.doc().camera.px_per_mm,
                    enter_px: SNAP_ENTER_DP * self.density,
                    exit_px: SNAP_EXIT_DP * self.density,
                    previous: previous.and_then(|a| a.snap),
                },
            );
            aim.point = result.point_or(cursor);
            aim.snap = result.hit;
            aim.candidates = result.candidates;
        }
        // 각도 구속은 점이 계속 움직이므로 종류가 같으면 같은 잠금으로 본다.
        let target = |s: Option<SnapHit>| {
            s.map(|h| (h.kind, h.entity, (!matches!(h.kind, SnapKind::Ortho | SnapKind::Polar)).then_some(h.point)))
        };
        let now = target(aim.snap);
        if now.is_some()
            && now != target(previous.and_then(|a| a.snap))
            && self.haptic.as_ref().is_none_or(|h| h.kind != "snap" || time_ns - h.time_ns >= HAPTIC_INTERVAL_NS)
        {
            self.buzz("snap");
        }
        self.aim = Some(aim);
        self.update_loupe();
    }

    fn update_loupe(&mut self) {
        let pressed = matches!(self.gesture, Gesture::Press { .. });
        let next = self.aim.filter(|a| pressed && self.mode == Mode::Plan && self.show_loupe(a)).map(|a| {
            let focus_px = self.doc().camera.world_to_screen(a.point, self.viewport);
            let d = self.density;
            let half = LOUPE_DP * 0.5 * d;
            let top = if self.bars_overlay { 56.0 * d } else { 0.0 } + half;
            // 기본은 포인터 좌상단. 가장자리나 상단 막대와 겹치면 반대 사분면으로 옮긴다.
            let x = if a.px.x - 76.0 * d - half < 0.0 { 76.0 } else { -76.0 };
            let y = if a.px.y - 100.0 * d < top { 100.0 } else { -100.0 };
            Loupe { center_px: a.px + Vec2::new(x, y) * d, focus_px, diameter_px: LOUPE_DP * d, zoom: LOUPE_ZOOM }
        });
        if next != self.loupe {
            self.loupe = next;
            self.touch();
        }
    }

    fn show_loupe(&self, a: &Aim) -> bool {
        // 이미 열린 루페는 손을 뗄 때까지 유지해 깜박이지 않게 한다.
        self.loupe.is_some() || a.candidates >= 2 || self.now_ns - a.still_since_ns >= LOUPE_DWELL_NS
    }

    // ── 도구 동작 ─────────────────────────────────────────────

    fn draw(&mut self, layer: Option<LayerId>, g: Geometry) -> ApiResult<EntityId> {
        let ids = self.editor.execute(Command::Draw { layer, geometry: vec![g] })?;
        self.buzz("confirm");
        Ok(ids[0])
    }

    /// 치수 레이어. 가져온 도면에는 없을 수 있으므로 이름으로 찾고 없으면 활성 레이어를 쓴다.
    fn dimension_layer(&self) -> Option<LayerId> {
        self.doc().layers().iter().find(|l| l.name == "치수").map(|l| l.id).or_else(|| {
            self.doc().layer(layers::DIMENSION).filter(|_| self.doc().active_layer().is_none()).map(|l| l.id)
        })
    }

    fn draw_dimension(&mut self, dimension: DimensionKind) -> ApiResult {
        let g = Geometry::Dimension { dimension, text: None };
        let label = g.dimension_label().unwrap_or_default();
        let layer = self.dimension_layer();
        self.draw(layer, g)?;
        self.measure = Some(json!({"kind": self.tool.name(), "text": label}));
        Ok(())
    }

    /// 배율·대칭에서 아직 대상 형상을 고르는 단계인지.
    fn picks_target(&self) -> bool {
        self.tool.transforms() && self.editor.selection().is_empty()
    }

    /// 드래그한 거리비. 시작점이 없으면 `None`.
    fn drag_factor(&self, p: Vec2) -> Option<f64> {
        let (base, start) = (self.points.last()?, self.scale_start?);
        Some(base.distance(p) / base.distance(start)).filter(|f| f.is_finite() && *f > 0.0)
    }

    fn scale_selection(&mut self, center: Vec2, factor: f64) -> ApiResult {
        let ids = self.editor.selection().to_vec();
        self.editor.execute(Command::Scale { ids, center, factor })?;
        self.points.clear();
        self.buzz("confirm");
        Ok(())
    }

    fn near_px(&self, a: Vec2, b: Vec2, dp: f64) -> bool {
        a.distance(b) <= self.mm(dp)
    }

    /// 점 하나를 확정한다. 실패하면 이미 찍은 점은 그대로 둔다.
    fn commit(&mut self, p: Vec2) -> ApiResult {
        if self.picks_target() {
            let id = self.pick(p)?;
            self.editor.select([id]);
            self.buzz("confirm");
            return Ok(());
        }
        let first = self.points.first().copied();
        let last = self.points.last().copied();
        match (self.tool, last) {
            (Tool::Line, Some(a)) => {
                let id = self.draw(None, Geometry::Line { a, b: p })?;
                self.points = vec![p];
                self.last_edit = Some(LastEdit::Line(id));
            }
            (Tool::Polyline, Some(a)) => {
                let closes = first.is_some_and(|f| self.points.len() >= 3 && self.near_px(p, f, SNAP_ENTER_DP));
                if closes {
                    self.draw_polyline(true)?;
                } else if self.near_px(p, a, SLOP_DP) {
                    self.finish_polyline()?;
                } else {
                    self.points.push(p);
                    self.buzz("confirm");
                }
            }
            (Tool::Circle, Some(center)) => {
                let id = self.draw(None, Geometry::Circle { center, radius: center.distance(p) })?;
                self.points.clear();
                self.last_edit = Some(LastEdit::Circle(id));
            }
            (Tool::Arc, Some(mid)) if self.points.len() == 2 => {
                let g = Geometry::arc_through(self.points[0], mid, p)?;
                self.draw(None, g)?;
                self.points.clear();
            }
            (Tool::Rectangle, Some(a)) => {
                self.draw(None, Geometry::rect_from_corners(a, p))?;
                self.points.clear();
            }
            (Tool::Distance, Some(a)) => {
                self.draw_dimension(DimensionKind::Linear { a, b: p, offset: self.mm(24.0) })?;
                self.points.clear();
            }
            (Tool::Move | Tool::Copy | Tool::Rotate, Some(base)) => {
                let ids = self.editor.selection().to_vec();
                let command = match self.tool {
                    Tool::Move => Command::Move { ids, delta: p - base },
                    Tool::Copy => Command::Copy { ids, delta: p - base },
                    _ if p.distance(base) <= dodo_core::geom::EPS => {
                        return Err(ApiError::field("angle", "회전 방향을 지정하세요"));
                    }
                    _ => Command::Rotate { ids, center: base, angle: (p - base).to_angle() },
                };
                self.editor.execute(command)?;
                self.points.clear();
                self.buzz("confirm");
            }
            (Tool::Text, _) => {
                // 입력창이 열린 동안의 늦은 입력이 자리를 옮기지 않게 한다.
                if self.text_prompt.is_none() {
                    self.text_prompt = Some(p);
                    self.buzz("confirm");
                }
            }
            (Tool::Scale, Some(base)) => {
                let factor = self.drag_factor(p).ok_or_else(|| {
                    ApiError::field("scale", "기준점에서 떨어진 곳을 누른 채 끌거나 배율을 숫자로 입력하세요")
                })?;
                self.scale_selection(base, factor)?;
            }
            (Tool::Mirror, Some(a)) => {
                if a.distance(p) <= dodo_core::geom::EPS {
                    return Err(ApiError::field("absolute", "대칭축의 첫 점과 다른 둘째 점을 지정하세요"));
                }
                let ids = self.editor.selection().to_vec();
                self.editor.execute(Command::Mirror { ids, a, b: p, keep_original: false })?;
                self.points.clear();
                self.buzz("confirm");
            }
            (t, _) if t.takes_points() => {
                if t.needs_selection() && self.editor.selection().is_empty() {
                    return Err(ApiError::new(ErrorCode::NotFound, "먼저 형상을 선택하세요"));
                }
                if last.is_some_and(|l| l.distance(p) <= dodo_core::geom::EPS) {
                    return Err(ApiError::field("absolute", "직전 점과 다른 위치를 지정하세요"));
                }
                self.points.push(p);
                self.buzz("confirm");
            }
            _ => return self.commit_pick(p),
        }
        self.angle_lock = None;
        Ok(())
    }

    fn pick(&self, p: Vec2) -> ApiResult<EntityId> {
        self.doc()
            .hit_test(p, self.mm(PICK_DP))
            .ok_or_else(|| ApiError::new(ErrorCode::NotFound, "가까운 형상이 없습니다"))
    }

    fn commit_pick(&mut self, p: Vec2) -> ApiResult {
        match self.tool {
            Tool::Trim => {
                let id = self.pick(p)?;
                self.editor.execute(Command::Trim { id, pick: p })?;
                self.buzz("confirm");
            }
            Tool::Extend => {
                let id = self.pick(p)?;
                self.editor.execute(Command::Extend { id, pick: p })?;
                self.buzz("confirm");
            }
            Tool::Delete => {
                let ids = vec![self.pick(p)?];
                self.editor.execute(Command::Delete { ids })?;
                self.buzz("delete");
            }
            Tool::Offset => {
                let selected = match self.editor.selection() {
                    [id] => Some(*id),
                    _ => None,
                };
                let Some(id) = self.picks.first().map(|k| k.0).or(selected) else {
                    let id = self.pick(p)?;
                    self.picks = vec![(id, p)];
                    self.editor.select([id]);
                    return Ok(());
                };
                let distance = self.offset_distance(id, p)?;
                self.editor.execute(Command::Offset { id, distance, side: p })?;
                self.picks.clear();
                self.editor.select([]);
                self.buzz("confirm");
            }
            Tool::Fillet | Tool::Chamfer => {
                let id = self.pick(p)?;
                let Some(&(first, pick_first)) = self.picks.first() else {
                    // 수치를 고쳐 다시 시도하는 동안 첫 선택을 유지하므로 쓸 수 없는 변은 여기서 막는다.
                    if self.straight_edge(id, p).is_none() {
                        let message = if self.tool == Tool::Chamfer {
                            "모따기할 직선이나 폴리선 변을 선택하세요"
                        } else {
                            "모깎기할 직선이나 폴리선 변을 선택하세요"
                        };
                        return Err(ApiError::new(ErrorCode::InvalidDimension, message));
                    }
                    self.picks.push((id, p));
                    return Ok(());
                };
                let size = self.length.unwrap_or(DEFAULT_CORNER_MM);
                self.editor.execute(if self.tool == Tool::Chamfer {
                    Command::Chamfer { first, pick_first, second: id, pick_second: p, distance: size }
                } else {
                    Command::Fillet { first, pick_first, second: id, pick_second: p, radius: size }
                })?;
                self.picks.clear();
                self.buzz("confirm");
            }
            Tool::Angle => {
                let id = self.pick(p)?;
                let Some(&(first, pick_first)) = self.picks.first() else {
                    self.picks.push((id, p));
                    return Ok(());
                };
                self.picks.clear();
                let d = self.angle_between(first, pick_first, id, p)?;
                self.draw_dimension(d)?;
            }
            Tool::Radius => {
                let id = self.pick(p)?;
                let arc = self.nearest_seg(id, p).filter(|s| matches!(s, Seg::Arc { .. }));
                let Some(Seg::Arc { center, .. }) = arc else {
                    return Err(ApiError::field("length", "원이나 호를 선택하세요"));
                };
                let edge = arc.map_or(p, |s| s.point_at(s.closest_param(p)));
                self.draw_dimension(DimensionKind::Radius { center, edge })?;
            }
            Tool::Area => {
                let id = self.pick(p)?;
                let g = self.doc().entity(id).map(|e| e.geometry.clone());
                let Some(g) = g.filter(Geometry::is_closed) else {
                    return Err(ApiError::new(ErrorCode::InvalidProfile, "닫힌 형상을 선택하세요"));
                };
                let area = path_area(&g.segments()).abs();
                self.measure = Some(json!({"kind": "area", "text": format!("{area:.2} mm²"), "value": area}));
                self.buzz("confirm");
            }
            _ => {}
        }
        Ok(())
    }

    fn offset_distance(&self, id: EntityId, p: Vec2) -> ApiResult<f64> {
        let e = self.doc().entity(id).ok_or_else(|| ApiError::new(ErrorCode::NotFound, "형상이 없습니다"))?;
        Ok(self.length.unwrap_or_else(|| e.geometry.distance(p)))
    }

    fn nearest_seg(&self, id: EntityId, p: Vec2) -> Option<Seg> {
        self.doc().entity(id)?.geometry.segments().into_iter().min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
    }

    /// 모깎기와 모따기가 받을 수 있는 변. 가장 가까운 변이 곡선이면 옆의 직선으로 대신하지 않는다.
    fn straight_edge(&self, id: EntityId, p: Vec2) -> Option<Seg> {
        let g = &self.doc().entity(id)?.geometry;
        let outline = matches!(g, Geometry::Line { .. } | Geometry::Polyline { .. } | Geometry::Rectangle { .. });
        self.nearest_seg(id, p).filter(|s| outline && matches!(s, Seg::Line { .. }))
    }

    /// 지금 조준한 변으로 확정하면 생길 모서리. 확정할 수 없으면 `None`이며 오류를 알리지 않는다.
    fn corner_preview(&self, p: Vec2) -> Option<edit::CornerPreview> {
        let preview = match self.tool {
            Tool::Chamfer => edit::preview_chamfer,
            Tool::Fillet => edit::preview_fillet,
            _ => return None,
        };
        let &(first, pick_first) = self.picks.first()?;
        let id = self.hover.or_else(|| self.pick(p).ok())?;
        let second = self.doc().entity(id)?;
        let size = self.length.unwrap_or(DEFAULT_CORNER_MM);
        let second = (id != first).then_some(&second.geometry);
        preview(&self.doc().entity(first)?.geometry, pick_first, second, p, size).ok()
    }

    fn angle_between(&self, first: EntityId, pa: Vec2, second: EntityId, pb: Vec2) -> ApiResult<DimensionKind> {
        let lines = (self.nearest_seg(first, pa), self.nearest_seg(second, pb));
        let (Some(a @ Seg::Line { .. }), Some(b @ Seg::Line { .. })) = lines else {
            return Err(ApiError::field("angle", "두 직선을 선택하세요"));
        };
        let vertex = *a
            .support_intersect(&b)
            .first()
            .ok_or_else(|| ApiError::field("angle", "평행한 두 직선은 각도가 없습니다"))?;
        let toward = |s: &Seg, p: Vec2| {
            let t = s.tangent_at(0.0);
            if (p - vertex).dot(t) >= 0.0 { t } else { -t }
        };
        let (da, db) = (toward(&a, pa), toward(&b, pb));
        let ccw = norm_angle(db.to_angle() - da.to_angle());
        let (start, sweep) = if ccw <= std::f64::consts::PI {
            (da.to_angle(), ccw)
        } else {
            (db.to_angle(), std::f64::consts::TAU - ccw)
        };
        let radius = ((vertex.distance(pa) + vertex.distance(pb)) * 0.5).max(self.mm(32.0));
        Ok(DimensionKind::Angular { vertex, radius, start, sweep })
    }

    fn draw_polyline(&mut self, closed: bool) -> ApiResult {
        let vertices = self.points.iter().map(|p| PolyVertex { point: *p, bulge: 0.0 }).collect();
        self.draw(None, Geometry::Polyline { vertices, closed })?;
        self.points.clear();
        Ok(())
    }

    /// 두 점 이상 찍은 폴리선은 버리지 않고 열린 폴리선으로 확정한다.
    fn finish_polyline(&mut self) -> ApiResult {
        if self.tool == Tool::Polyline && self.points.len() >= 2 { self.draw_polyline(false) } else { Ok(()) }
    }

    // ── 정밀 입력 ─────────────────────────────────────────────

    pub fn submit_dimension(&mut self, field: &str, value: &str) -> ApiResult {
        let number = |text: &str| -> ApiResult<f64> {
            text.trim()
                .replace('−', "-")
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| ApiError::field(field, "숫자를 확인하세요"))
        };
        let pair = |text: &str| -> ApiResult<Vec2> {
            let (x, y) = text.split_once(',').ok_or_else(|| ApiError::field(field, "x,y 두 값을 입력하세요"))?;
            Ok(Vec2::new(number(x)?, number(y)?))
        };
        let attach = |e: ApiError| ApiError { field: e.field.or(Some(field.into())), ..e };
        match field {
            "height" => {
                let mm = number(value)?;
                if mm <= 0.0 {
                    return Err(ApiError::field(field, "높이는 양수여야 합니다"));
                }
                let dragging = self.last_height_ns.is_some_and(|t| self.now_ns - t <= HEIGHT_DRAG_NS);
                if dragging {
                    self.editor.drag_height(mm).map_err(|e| attach(e.into()))?;
                } else {
                    self.editor.execute(Command::SetHeight { mm }).map_err(|e| attach(e.into()))?;
                }
                self.last_height_ns = Some(self.now_ns);
                Ok(())
            }
            "length" => {
                let v = number(value)?;
                if self.tool == Tool::Chamfer {
                    if v < 0.0 {
                        return Err(ApiError::field(field, "모따기 거리는 0 이상이어야 합니다"));
                    }
                } else if v <= 0.0 && self.tool == Tool::Fillet {
                    return Err(ApiError::field(field, "반지름은 0보다 커야 합니다"));
                } else if v <= 0.0 {
                    return Err(ApiError::field(field, "길이는 양수여야 합니다"));
                }
                self.submit_length(v).map_err(attach)
            }
            "scale" => {
                let factor = number(value)?;
                if factor <= 0.0 {
                    return Err(ApiError::field(field, "배율은 양수여야 합니다"));
                }
                if self.tool != Tool::Scale {
                    return Err(ApiError::field(field, "배율 도구를 먼저 선택하세요"));
                }
                if self.picks_target() {
                    return Err(ApiError::field(field, "먼저 형상을 선택하세요"));
                }
                let base = self.reference(field)?;
                self.scale_selection(base, factor).map_err(attach)
            }
            "angle" => self.submit_angle(number(value)?.to_radians()).map_err(attach),
            "absolute" => {
                let p = pair(value)?;
                self.submit_point(p).map_err(attach)
            }
            "relative" => {
                let d = pair(value.trim().trim_start_matches('@'))?;
                let from = self.reference(field)?;
                self.submit_point(from + d).map_err(attach)
            }
            _ => Err(ApiError::field(field, "알 수 없는 입력 항목입니다")),
        }
    }

    fn reference(&self, field: &str) -> ApiResult<Vec2> {
        self.points.last().copied().ok_or_else(|| ApiError::field(field, "기준점을 먼저 지정하세요"))
    }

    fn submit_point(&mut self, p: Vec2) -> ApiResult {
        if self.mode != Mode::Plan || !self.tool.takes_points() || self.picks_target() {
            return Err(ApiError::field("absolute", "좌표를 받는 도구를 먼저 선택하세요"));
        }
        self.last_edit = None;
        self.commit(p)
    }

    fn submit_length(&mut self, length: f64) -> ApiResult {
        match (self.last_edit, self.tool) {
            // 방금 자유롭게 그린 형상의 치수를 바로잡는다.
            (Some(LastEdit::Line(id)), _) => {
                if let Some(Geometry::Line { a, b }) = self.doc().entity(id).map(|e| e.geometry.clone()) {
                    return self.replace_line(id, a, a + (b - a).normalize() * length);
                }
            }
            (Some(LastEdit::Circle(id)), _) => {
                if let Some(Geometry::Circle { center, .. }) = self.doc().entity(id).map(|e| e.geometry.clone()) {
                    let geometry = Geometry::Circle { center, radius: length };
                    self.editor.execute(Command::Replace { id, geometry })?;
                    self.buzz("confirm");
                    return Ok(());
                }
            }
            (None, Tool::Offset | Tool::Fillet | Tool::Chamfer) => {
                self.length = Some(length);
                return Ok(());
            }
            _ => {}
        }
        if !self.tool.takes_points()
            || matches!(self.tool, Tool::Rotate | Tool::Arc | Tool::Text | Tool::Scale | Tool::Mirror)
        {
            return Err(ApiError::field("length", "이 도구는 길이를 받지 않습니다"));
        }
        let from = self.reference("length")?;
        let dir = match (self.angle_lock, self.aim) {
            (Some(a), _) => unit(a),
            (None, Some(a)) => (a.point - from).try_normalize().unwrap_or(Vec2::X),
            (None, None) => Vec2::X,
        };
        self.commit(from + dir * length)
    }

    fn submit_angle(&mut self, angle: f64) -> ApiResult {
        if let Some(LastEdit::Line(id)) = self.last_edit
            && let Some(Geometry::Line { a, b }) = self.doc().entity(id).map(|e| e.geometry.clone())
        {
            return self.replace_line(id, a, a + unit(angle) * a.distance(b));
        }
        if !self.tool.takes_points() || matches!(self.tool, Tool::Text | Tool::Scale) {
            return Err(ApiError::field("angle", "이 도구는 각도를 받지 않습니다"));
        }
        let base = self.reference("angle")?;
        // 대칭축은 방향만으로 정해진다.
        if matches!(self.tool, Tool::Rotate | Tool::Mirror) {
            return self.commit(base + unit(angle));
        }
        // 길이가 정해질 때까지 방향만 고정한다.
        self.angle_lock = Some(angle);
        Ok(())
    }

    fn replace_line(&mut self, id: EntityId, a: Vec2, b: Vec2) -> ApiResult {
        self.editor.execute(Command::Replace { id, geometry: Geometry::Line { a, b } })?;
        self.points = vec![b];
        self.buzz("confirm");
        Ok(())
    }

    // ── 표시 상태 ─────────────────────────────────────────────

    /// PDF 영역 오버레이. 월드 좌표를 지금 카메라로 다시 투영하므로 탐색해도 도면에 붙어 있다.
    /// 대기 중이면 `None`이고, 첫 모서리만 찍었으면 두 점이 같다.
    fn pdf_frame(&self) -> Option<PdfCaptureOverlay> {
        let px = |p: Vec2| self.doc().camera.world_to_screen(p, self.viewport);
        let (a, b) = match self.pdf {
            PdfCapture { region: Some(r), .. } => (px(r.min), px(r.max)),
            PdfCapture { drag: Some((a, b)), .. } => (px(a), px(b)),
            PdfCapture { corner: Some(c), .. } => (px(c), px(c)),
            _ => return None,
        };
        // 화면의 Y축은 월드와 반대라 투영한 뒤에 축마다 크기를 비교한다.
        Some(PdfCaptureOverlay { min_px: a.min(b), max_px: a.max(b), confirmed: self.pdf.region.is_some() })
    }

    fn overlay(&self) -> Overlay {
        let aim = self.aim;
        let reference = self.points.last().copied();
        let (mut preview, mut ghost) = (vec![], vec![]);
        let transformed = |m: Similarity| {
            let selected = self.editor.selection().iter().take(MAX_PREVIEW_ENTITIES);
            selected.filter_map(|id| self.doc().entity(*id)).map(|e| e.geometry.transform(&m)).collect::<Vec<_>>()
        };
        if self.tool == Tool::Polyline && self.points.len() > 1 {
            let vertices = self.points.iter().map(|p| PolyVertex { point: *p, bulge: 0.0 }).collect();
            preview.push(Geometry::Polyline { vertices, closed: false });
        }
        if let (Some(from), Some(aim)) = (reference, aim) {
            let to = aim.point;
            match self.tool {
                Tool::Line | Tool::Polyline => preview.push(Geometry::Line { a: from, b: to }),
                Tool::Circle => preview.push(Geometry::Circle { center: from, radius: from.distance(to) }),
                Tool::Rectangle => preview.push(Geometry::rect_from_corners(from, to)),
                Tool::Arc => preview.push(match self.points[..] {
                    [a, mid] => Geometry::arc_through(a, mid, to).unwrap_or(Geometry::Line { a, b: to }),
                    _ => Geometry::Line { a: from, b: to },
                }),
                Tool::Distance => preview.push(Geometry::Dimension {
                    dimension: DimensionKind::Linear { a: from, b: to, offset: self.mm(24.0) },
                    text: None,
                }),
                Tool::Move | Tool::Copy | Tool::Rotate => {
                    let m = if self.tool == Tool::Rotate {
                        Similarity::rotation(from, (to - from).to_angle())
                    } else {
                        Similarity::translation(to - from)
                    };
                    preview = transformed(m);
                }
                Tool::Scale => ghost.extend(self.drag_factor(to).map(|f| transformed(Similarity::scale(from, f)))),
                Tool::Mirror => ghost.extend(Similarity::mirror(from, to).map(transformed)),
                _ => {}
            }
        }
        if let (Tool::Offset, [id], Some(aim)) = (self.tool, self.editor.selection(), aim)
            && let Some(e) = self.doc().entity(*id)
        {
            let distance = self.length.unwrap_or_else(|| e.geometry.distance(aim.point));
            preview.extend(edit::offset(&e.geometry, distance, aim.point).ok());
        }
        let (mut extension, mut markers) = (vec![], vec![]);
        if let (Tool::Extend, Some(id), Some(aim)) = (self.tool, self.hover, aim)
            && let Ok(e) = edit::extend(self.doc(), id, aim.point)
        {
            markers.push(e.added.end());
            extension.push(Geometry::from_seg(&e.added));
        }
        let corner = aim.and_then(|a| self.corner_preview(a.point));
        let preview_on_original = corner.is_some();
        if let Some(c) = corner {
            markers = c.points;
            preview.extend(c.link);
        }
        // 후보가 없거나 확정할 수 없어도 첫 선택은 계속 보인다.
        let picked =
            self.picks.first().filter(|_| matches!(self.tool, Tool::Fillet | Tool::Chamfer)).and_then(|&(id, p)| {
                let edge = self.straight_edge(id, p)?;
                Some((edge, edge.point_at(edge.closest_param(p))))
            });
        let constrained = aim.and_then(|a| a.snap).is_some_and(|s| matches!(s.kind, SnapKind::Ortho | SnapKind::Polar));
        Overlay {
            preview,
            preview_on_original,
            picked,
            ghost: ghost.into_iter().flatten().collect(),
            extension,
            markers,
            base_point: reference.filter(|_| self.tool.transforms()).or(self.text_prompt),
            axis: aim.filter(|_| self.tool == Tool::Mirror).and_then(|a| Some((reference?, a.point))),
            cursor: aim.map(|a| Cursor {
                px: self.doc().camera.world_to_screen(a.point, self.viewport),
                touch_px: a.touch_px,
                snap: a.snap.map(|s| s.kind),
            }),
            tracking: aim.filter(|_| constrained).and_then(|a| Some((reference?, a.point))),
            selection_box: self.selection_box,
            pdf_capture: self.pdf_frame(),
            loupe: self.loupe,
            hover: self.hover.or(self.picks.first().map(|k| k.0)),
        }
    }

    /// 배지와 키패드에 보여 줄 현재 벡터.
    fn vector(&self) -> Option<(Vec2, Vec2)> {
        if let Some(edit) = self.last_edit {
            return match (
                edit,
                self.doc()
                    .entity(match edit {
                        LastEdit::Line(i) | LastEdit::Circle(i) => i,
                    })?
                    .geometry
                    .clone(),
            ) {
                (LastEdit::Line(_), Geometry::Line { a, b }) => Some((a, b)),
                (LastEdit::Circle(_), Geometry::Circle { center, radius }) => Some((center, center + Vec2::X * radius)),
                _ => None,
            };
        }
        let from = *self.points.last()?;
        self.aim.map(|a| (from, a.point)).filter(|(a, b)| a.distance(*b) > 1e-9)
    }

    /// 계약 v1의 HUD 상태. `docRevision` 이하의 키는 하위 호환 확장이다.
    pub fn hud(&self) -> Value {
        let screen = |p: Vec2| self.doc().camera.world_to_screen(p, self.viewport);
        let vector = self.vector().filter(|_| self.mode == Mode::Plan);
        let scale_base = self.points.last().filter(|_| self.tool == Tool::Scale).map(|&p| screen(p));
        let badge = vector.map(|(a, b)| {
            // 선분 중점에서 법선 방향 24dp. 화면에서 위쪽에 오는 법선을 고른다.
            let (pa, pb) = (screen(a), screen(b));
            let n = left((pb - pa).normalize_or_zero());
            let n = if n.y > 0.0 { -n } else { n };
            let at = (pa + pb) * 0.5 + n * 24.0 * self.density;
            json!({
                "xPx": at.x, "yPx": at.y,
                "length": a.distance(b),
                "angle": norm_angle((b - a).to_angle()).to_degrees(),
            })
        });
        // 배율은 조준하지 않아도 기준점 곁의 배지로 수치 입력을 열 수 있어야 한다.
        let badge = scale_base
            .map(|p| json!({"xPx": p.x, "yPx": p.y - 32.0 * self.density, "length": 0.0, "angle": 0.0}))
            .or(badge);
        let factor = self.aim.filter(|_| self.tool == Tool::Scale).and_then(|a| self.drag_factor(a.point));
        let dimension = match (vector, self.length) {
            _ if self.tool == Tool::Scale => {
                factor.map_or(Value::Null, |f| json!({"field": "scale", "value": format!("{f:.3}")}))
            }
            (Some((a, b)), _) => json!({"field": "length", "value": format!("{:.2}", a.distance(b))}),
            (None, Some(v)) => json!({"field": "length", "value": v.to_string()}),
            _ if matches!(self.tool, Tool::Fillet | Tool::Chamfer) => {
                json!({"field": "length", "value": DEFAULT_CORNER_MM.to_string()})
            }
            _ => Value::Null,
        };
        let history = self.editor.history();
        json!({
            "mode": if self.mode == Mode::Plan { "2d" } else { "3d" },
            "tool": self.tool.name(),
            "unit": "mm",
            "cursor": self.aim.map(|a| {
                let px = screen(a.point);
                json!({"x": a.point.x, "y": a.point.y, "xPx": px.x, "yPx": px.y})
            }),
            "snap": self.aim.and_then(|a| a.snap).map(|s| json!({"kind": s.kind.name(), "entityId": s.entity})),
            "enabledSnaps": self.snaps.enabled().map(SnapKind::name).collect::<Vec<_>>(),
            "selection": self.editor.selection(),
            "selectionSummary": self.selection_summary(),
            "dimension": dimension,
            "heightMm": self.doc().height_mm(),
            "gridStepMm": self.doc().grid_step_mm(),
            "showGrid": self.show_grid,
            "viewPreset": dodo_core::ViewPreset::ALL.iter()
                .find_map(|&(preset, name)| (Some(preset) == self.view_preset).then_some(name)),
            "solidSummary": self
                .computed_solid(SolidUse::Model)
                .and_then(|s| s.result.as_ref().ok())
                .map(|m| m.summary),
            "textPrompt": self.text_prompt.map(|p| {
                json!({"x": p.x, "y": p.y, "defaultHeightMm": DEFAULT_TEXT_HEIGHT_MM})
            }),
            "canUndo": history.can_undo(),
            "canRedo": history.can_redo(),
            "dirty": history.position() != 0,
            "haptic": self.haptic.as_ref().map(|h| json!({"id": h.id, "kind": h.kind})),
            "lastError": self.last_error.as_ref().map(|(id, e)| {
                json!({"id": id, "code": e.code, "message": e.message, "field": e.field})
            }),
            "docRevision": format!("{}:{}", self.document_serial, history.position()),
            "name": self.doc().name,
            "pending": !self.points.is_empty() || !self.picks.is_empty() || self.text_prompt.is_some()
                || self.pdf.corner.is_some() || self.pdf.drag.is_some() || self.pdf.region.is_some(),
            "pdfRegion": self.pdf.region.map(|r| json!({
                "minX": r.min.x, "minY": r.min.y, "maxX": r.max.x, "maxY": r.max.y,
                "widthMm": r.size().x, "heightMm": r.size().y,
            })),
            "pdfDraftSize": self.pdf.drag.map(|(a, b)| {
                let size = (b - a).abs();
                json!({"widthMm": size.x, "heightMm": size.y})
            }),
            // 2D 카메라의 배율과, 숨긴 것까지 포함한 문서 전체의 객체 수.
            "zoomPxPerMm": self.doc().camera.px_per_mm,
            "entityCount": self.doc().entities().len(),
            "badge": badge,
            "measure": self.measure,
            "loupe": self.loupe.map(|l| json!({
                "xPx": l.center_px.x, "yPx": l.center_px.y, "radiusPx": l.diameter_px * 0.5,
            })),
        })
    }

    pub fn layers(&self) -> Value {
        let mut counts = HashMap::<LayerId, usize>::new();
        for e in self.doc().entities() {
            *counts.entry(e.layer).or_default() += 1;
        }
        let layers: Vec<_> = self
            .doc()
            .layers()
            .iter()
            .map(|l| {
                json!({
                    "id": l.id, "name": l.name, "color": l.color_hex(), "visible": l.visible, "locked": l.locked,
                    "lineType": l.line_type.name(), "extrudable": l.extrudable,
                    "entityCount": counts.get(&l.id).copied().unwrap_or(0),
                })
            })
            .collect();
        json!({"activeId": self.doc().active_layer(), "layers": layers})
    }

    pub fn camera(&self) -> Camera2D {
        self.doc().camera
    }
    pub fn camera_3d(&self) -> Option<Camera3D> {
        self.camera_3d
    }
}

fn layer_id(id: i64) -> ApiResult<LayerId> {
    u64::try_from(id).map_err(|_| ApiError::new(ErrorCode::NotFound, format!("레이어 {id}을(를) 찾을 수 없습니다")))
}

fn navigation(pointers: &[Pointer]) -> Option<Gesture> {
    let mut fingers = pointers.iter().filter(|p| !p.tool.is_pen()).map(|p| Vec2::new(p.x_px, p.y_px));
    let (a, b) = (fingers.next()?, fingers.next()?);
    let v = b - a;
    Some(Gesture::Navigate { mid: (a + b) * 0.5, distance: v.length(), angle: v.to_angle() })
}
