//! JNI 계약 v1의 JSON 형식.

use dodo_core::CadError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidHandle,
    InvalidDimension,
    InvalidEvent,
    UnsupportedVersion,
    LayerLocked,
    NotFound,
    DxfIo,
    InvalidProfile,
    SurfaceLost,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    pub field: Option<String>,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), field: None }
    }
    pub fn field(field: &str, message: impl Into<String>) -> Self {
        Self { code: ErrorCode::InvalidDimension, message: message.into(), field: Some(field.into()) }
    }
}

impl From<CadError> for ApiError {
    fn from(e: CadError) -> Self {
        let code = match e {
            CadError::InvalidGeometry(_) => ErrorCode::InvalidDimension,
            CadError::LayerLocked(_) => ErrorCode::LayerLocked,
            CadError::NotFound(_) => ErrorCode::NotFound,
            CadError::InvalidProfile(_) => ErrorCode::InvalidProfile,
            // 계약에 문서 전용 코드가 없어 파일 입출력 오류로 묶는다.
            CadError::Dxf(_) | CadError::Dwg(_) | CadError::Json(_) => ErrorCode::DxfIo,
            CadError::UnsupportedVersion(_) => ErrorCode::UnsupportedVersion,
        };
        Self::new(code, e.to_string())
    }
}

pub fn success(revision: u64, data: Value, warnings: &[String]) -> String {
    json!({"version": VERSION, "ok": true, "revision": revision, "data": data, "warnings": warnings, "error": null})
        .to_string()
}

pub fn failure(revision: u64, error: &ApiError) -> String {
    json!({"version": VERSION, "ok": false, "revision": revision, "data": null, "warnings": [], "error": error})
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Down,
    PointerDown,
    Move,
    PointerUp,
    Up,
    Cancel,
    Hover,
    /// 휠·트랙패드 스크롤. 첫 포인터가 커서 위치다.
    Scroll,
}

/// 누른 채 끌면 작도 대신 탐색하는 `MotionEvent.buttonState` 비트:
/// SECONDARY | TERTIARY | STYLUS_PRIMARY | STYLUS_SECONDARY.
pub const NAVIGATION_BUTTONS: u32 = 0x02 | 0x04 | 0x20 | 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PointerTool {
    Finger,
    Stylus,
    Eraser,
    Mouse,
    #[serde(other)]
    Unknown,
}

impl PointerTool {
    /// 가림이 없어 오프셋이 필요 없는 입력.
    pub fn is_precise(self) -> bool {
        matches!(self, Self::Stylus | Self::Eraser | Self::Mouse)
    }
    pub fn is_pen(self) -> bool {
        matches!(self, Self::Stylus | Self::Eraser)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pointer {
    pub id: i32,
    pub tool: PointerTool,
    pub x_px: f64,
    pub y_px: f64,
    #[serde(default)]
    pub pressure: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchEvent {
    pub version: u32,
    pub action: Action,
    pub changed_id: i32,
    pub time_ns: i64,
    pub pointers: Vec<Pointer>,
    /// 세로 스크롤 축의 원값. `scroll`에서만 쓴다.
    #[serde(default)]
    pub scroll_y: f64,
    /// 눌려 있는 버튼 전체의 비트마스크.
    #[serde(default)]
    pub button_state: u32,
}

impl TouchEvent {
    /// 이 포인터의 끌기가 버튼 탐색인지. 손가락에는 버튼이 없다.
    pub fn navigates(&self, p: &Pointer) -> bool {
        p.tool.is_precise() && self.button_state & NAVIGATION_BUTTONS != 0
    }

    pub fn parse(text: &str) -> Result<Self, ApiError> {
        let invalid = |m: String| ApiError::new(ErrorCode::InvalidEvent, m);
        // 다른 버전은 나머지 필드의 모양이 달라도 버전 오류로 알린다.
        let value: Value = serde_json::from_str(text).map_err(|e| invalid(e.to_string()))?;
        match value.get("version").and_then(Value::as_u64) {
            Some(v) if v == u64::from(VERSION) => {}
            Some(v) => {
                return Err(ApiError::new(
                    ErrorCode::UnsupportedVersion,
                    format!("지원하지 않는 이벤트 버전입니다: {v}"),
                ));
            }
            None => return Err(invalid("이벤트 버전이 없습니다".into())),
        }
        let event: Self = serde_json::from_value(value).map_err(|e| invalid(e.to_string()))?;
        if event.pointers.iter().any(|p| !(p.x_px.is_finite() && p.y_px.is_finite() && p.pressure.is_finite())) {
            return Err(invalid("좌표가 유한한 수가 아닙니다".into()));
        }
        if !event.scroll_y.is_finite() {
            return Err(invalid("스크롤 값이 유한한 수가 아닙니다".into()));
        }
        if event.action == Action::Scroll && event.pointers.is_empty() {
            return Err(invalid("스크롤에는 커서 위치가 필요합니다".into()));
        }
        Ok(event)
    }
}
