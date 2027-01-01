//! JSON으로 받는 선택·속성·배열 명령. 형식을 모두 검사한 뒤에만 편집을 시작한다.

use super::{ApiResult, Mode, Session, Tool, summary};
use crate::protocol::{ApiError, ErrorCode};
use dodo_core::document::parse_hex;
use dodo_core::geom::{norm_angle, unit};
use dodo_core::{CadError, Command, EntityId, Geometry, LineType, Vec2, ViewPreset};
use serde_json::{Map, Value};

fn malformed(field: Option<&str>) -> ApiError {
    ApiError {
        code: ErrorCode::InvalidEvent, message: "요청 형식을 확인하세요".into(), field: field.map(Into::into)
    }
}

fn missing_selection() -> ApiError {
    ApiError::new(ErrorCode::NotFound, "선택한 객체를 찾을 수 없습니다")
}

/// 선택을 대상으로 하는 명령의 오류를 객체 번호나 레이어 이름 없이 알린다.
fn selection_error(e: CadError) -> ApiError {
    match e {
        CadError::LayerLocked(_) => ApiError::new(ErrorCode::LayerLocked, "잠긴 레이어는 변경할 수 없습니다"),
        CadError::NotFound(_) => missing_selection(),
        e => e.into(),
    }
}

/// 요청의 키와 값. 형이 다르면 형식 오류, 형은 맞지만 받을 수 없는 값이면 해당 항목의 오류다.
struct Fields(Map<String, Value>);

impl Fields {
    fn parse(text: &str) -> ApiResult<Self> {
        match serde_json::from_str(text) {
            Ok(Value::Object(map)) => Ok(Self(map)),
            _ => Err(malformed(None)),
        }
    }
    /// 빠지거나 남는 키가 없는지.
    fn expect(&self, keys: &[&str]) -> ApiResult {
        let missing = keys.iter().find(|k| !self.0.contains_key(**k)).copied();
        let extra = self.0.keys().map(String::as_str).find(|k| !keys.contains(k));
        match missing.or(extra) {
            Some(key) => Err(malformed(Some(key))),
            None => Ok(()),
        }
    }
    fn get<'a, T>(&'a self, key: &str, read: impl FnOnce(&'a Value) -> Option<T>) -> ApiResult<T> {
        self.0.get(key).and_then(read).ok_or_else(|| malformed(Some(key)))
    }
    fn text(&self, key: &str) -> ApiResult<&str> {
        self.get(key, Value::as_str)
    }
    fn flag(&self, key: &str) -> ApiResult<bool> {
        self.get(key, Value::as_bool)
    }
    /// 단위가 붙는 수. JSON 수는 언제나 유한하다.
    fn number(&self, key: &str) -> ApiResult<f64> {
        self.get(key, Value::as_f64).and_then(|v| if v.is_finite() { Ok(v) } else { Err(malformed(Some(key))) })
    }
    fn positive(&self, key: &str, message: &str) -> ApiResult<f64> {
        let v = self.number(key)?;
        if v > 0.0 { Ok(v) } else { Err(ApiError::field(key, message)) }
    }
    fn integer(&self, key: &str, min: u64, message: &str) -> ApiResult<u64> {
        let n = self.get(key, Value::as_number)?;
        n.as_u64().filter(|&n| n >= min).ok_or_else(|| ApiError::field(key, message))
    }
    fn count(&self, key: &str, min: u64, message: &str) -> ApiResult<usize> {
        // 담지 못할 만큼 큰 개수는 코어가 상한 오류로 거절한다.
        Ok(usize::try_from(self.integer(key, min, message)?).unwrap_or(usize::MAX))
    }
}

/// 화면이 받은 값을 고치지 않고 돌려보냈는지. 단위 변환의 반올림만 허용한다.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

/// 고치지 않은 각도는 저장된 라디안을 그대로 쓴다.
fn rotation(fields: &Fields, current: f64) -> ApiResult<f64> {
    let deg = fields.number("rotationDeg")?;
    Ok(if same(deg, current.to_degrees()) { current } else { deg.to_radians() })
}

fn resized(fields: &Fields, key: &str, current: f64, message: &str) -> ApiResult<f64> {
    let v = fields.positive(key, message)?;
    Ok(if same(v, current) { current } else { v })
}

/// 중심을 고정한 호. 음수 회전각은 시계 방향으로 그린 뒤 같은 궤적의 반시계 호로 바꾼다.
fn arc(fields: &Fields, center: Vec2, radius: f64, start: f64, sweep: f64) -> ApiResult<Geometry> {
    const SWEEP: &str = "회전각은 0°를 제외한 −360° 초과 360° 미만으로 입력하세요";
    let radius = resized(fields, "radiusMm", radius, "반지름은 0보다 커야 합니다")?;
    let start_deg = fields.number("startDeg")?.rem_euclid(360.0);
    let sweep_deg = fields.number("sweepDeg")?;
    if !(sweep_deg != 0.0 && sweep_deg.abs() < 360.0) {
        return Err(ApiError::field("sweepDeg", SWEEP));
    }
    let start = if same(start_deg, norm_angle(start).to_degrees()) { start } else { start_deg.to_radians() };
    let sweep = if same(sweep_deg, sweep.to_degrees()) { sweep } else { sweep_deg.to_radians() };
    let (start, sweep) = if sweep < 0.0 { (norm_angle(start + sweep), -sweep) } else { (start, sweep) };
    let arc = |radius, sweep| Geometry::Arc { center, radius, start, sweep };
    // 형식은 맞지만 너무 작거나 큰 값을 해당 항목의 오류로 알린다.
    arc(1.0, sweep).validate().map_err(|_| ApiError::field("sweepDeg", SWEEP))?;
    let g = arc(radius, sweep);
    g.validate().map_err(|_| ApiError::field("radiusMm", "반지름을 확인하세요"))?;
    Ok(g)
}

impl Session {
    /// 선택과 속성을 바꾸는 요청을 실행한다. 선택이나 문서가 실제로 달라졌으면 참.
    pub fn execute_action(&mut self, action_json: &str) -> ApiResult<bool> {
        let fields = Fields::parse(action_json)?;
        let action = fields.text("action")?;
        let command = match action {
            "selectAll" => {
                fields.expect(&["action"])?;
                return Ok(self.select_all());
            }
            "clearSelection" => {
                fields.expect(&["action"])?;
                return Ok(self.clear_selection());
            }
            "setEntityLayer" => {
                fields.expect(&["action", "layerId"])?;
                let layer = fields.integer("layerId", 1, "옮길 레이어를 확인하세요")?;
                let ids = self.targets()?;
                let target = self.doc().layer(layer);
                if !target.is_some_and(|l| l.visible) {
                    let reason = if target.is_some() {
                        "숨긴 레이어로는 옮길 수 없습니다"
                    } else {
                        "레이어를 찾을 수 없습니다"
                    };
                    return Err(ApiError {
                        field: Some("layerId".into()),
                        ..ApiError::new(ErrorCode::NotFound, reason)
                    });
                }
                Command::SetEntityLayer { ids, layer }
            }
            "setEntityConstruction" => {
                fields.expect(&["action", "construction"])?;
                let construction = fields.flag("construction")?;
                Command::SetEntityConstruction { ids: self.targets()?, construction }
            }
            "updateEntity" => self.update_entity(&fields)?,
            "rectangularArray" => {
                fields.expect(&["action", "rows", "cols", "dx", "dy"])?;
                let rows = fields.count("rows", 1, "행 수는 1 이상의 정수로 입력하세요")?;
                let cols = fields.count("cols", 1, "열 수는 1 이상의 정수로 입력하세요")?;
                let (dx, dy) = (fields.number("dx")?, fields.number("dy")?);
                for (key, step, repeats) in [("dx", dx, cols > 1), ("dy", dy, rows > 1)] {
                    if repeats && step == 0.0 {
                        return Err(ApiError::field(key, "복사하는 방향의 간격은 0일 수 없습니다"));
                    }
                }
                Command::RectangularArray { ids: self.targets()?, rows, cols, dx, dy }
            }
            "polarArray" => {
                fields.expect(&["action", "cx", "cy", "count", "angleDeg", "rotateItems"])?;
                let center = Vec2::new(fields.number("cx")?, fields.number("cy")?);
                let count = fields.count("count", 2, "총 개수는 2 이상의 정수로 입력하세요")?;
                let degrees = fields.number("angleDeg")?;
                if degrees == 0.0 || degrees.abs() > 360.0 {
                    return Err(ApiError::field("angleDeg", "전체 각도는 0°를 제외한 −360°~360°로 입력하세요"));
                }
                let rotate_items = fields.flag("rotateItems")?;
                Command::PolarArray { ids: self.targets()?, center, count, angle: degrees.to_radians(), rotate_items }
            }
            "explode" => {
                fields.expect(&["action"])?;
                self.require_plan()?;
                Command::Explode { ids: self.targets()? }
            }
            "join" => {
                fields.expect(&["action"])?;
                self.require_plan()?;
                Command::Join { ids: self.targets()? }
            }
            "updateLayer" => return self.update_layer(&fields),
            "setGridVisible" => {
                fields.expect(&["action", "visible"])?;
                let visible = fields.flag("visible")?;
                return Ok(std::mem::replace(&mut self.show_grid, visible) != visible);
            }
            "setView3D" => return self.set_view_3d(&fields),
            _ => return Err(malformed(Some("action"))),
        };
        self.edit_selection(command)
    }

    fn require_plan(&self) -> ApiResult {
        match self.mode {
            Mode::Plan => Ok(()),
            Mode::Solid => Err(ApiError::new(ErrorCode::InvalidEvent, "2D 도면에서만 사용할 수 있습니다")),
        }
    }

    /// 레이어의 네 속성을 한 번에 바꾼다. 표시·잠금·순서와 활성 레이어는 그대로다.
    fn update_layer(&mut self, fields: &Fields) -> ApiResult<bool> {
        fields.expect(&["action", "layerId", "name", "colorHex", "lineType", "extrudable"])?;
        let layer = fields.integer("layerId", 1, "편집할 레이어를 확인하세요")?;
        let name = fields.text("name")?.to_string();
        let color = parse_hex(fields.text("colorHex")?)
            .ok_or_else(|| ApiError::field("colorHex", "색상은 #RRGGBB 형식이어야 합니다"))?;
        let line_type = fields.get("lineType", |v| LineType::parse(v.as_str()?))?;
        let extrudable = fields.flag("extrudable")?;
        let before = self.editor.history().position();
        self.editor.execute(Command::UpdateLayer { layer, name, color, line_type, extrudable }).map_err(|e| {
            let field = if matches!(e, CadError::NotFound(_)) { "layerId" } else { "name" };
            ApiError { field: Some(field.into()), ..e.into() }
        })?;
        self.layers_revision();
        let changed = self.editor.history().position() != before;
        if changed {
            self.reset_command();
            self.buzz("confirm");
        }
        Ok(changed)
    }

    /// 표준 시점으로 돌려 현재 모델에 맞춘다. 실패하면 보던 시점을 그대로 둔다.
    fn set_view_3d(&mut self, fields: &Fields) -> ApiResult<bool> {
        fields.expect(&["action", "preset"])?;
        let preset = fields.get("preset", |v| ViewPreset::parse(v.as_str()?))?;
        if self.mode != Mode::Solid {
            return Err(ApiError::new(ErrorCode::InvalidEvent, "3D 보기에서만 사용할 수 있습니다"));
        }
        let camera = Some(self.fitted_camera_3d()?.facing(preset.angles()));
        let changed = self.camera_3d != camera || self.view_preset != Some(preset);
        self.view_preset = Some(preset);
        if changed {
            self.camera_3d = camera;
            self.buzz("tool");
        }
        Ok(changed)
    }

    /// 편집 대상은 언제나 실행하는 순간의 선택이다.
    fn targets(&self) -> ApiResult<Vec<EntityId>> {
        let ids = self.editor.selection();
        if ids.is_empty() { Err(missing_selection()) } else { Ok(ids.to_vec()) }
    }

    fn edit_selection(&mut self, command: Command) -> ApiResult<bool> {
        let before = self.editor.history().position();
        self.editor.execute(command).map_err(selection_error)?;
        let changed = self.editor.history().position() != before;
        if changed {
            self.layers_revision();
            self.reset_command();
            self.buzz("confirm");
        }
        Ok(changed)
    }

    /// 진행 중인 단계를 버리고 보이고 잠기지 않은 형상을 모두 고른다. 이력에는 남기지 않는다.
    fn select_all(&mut self) -> bool {
        self.reset_command();
        if self.mode == Mode::Plan && self.tool != Tool::PdfArea {
            self.tool = Tool::Select;
        }
        let before = self.editor.selection().to_vec();
        let ids: Vec<EntityId> = self.doc().entities().map(|e| e.id).collect();
        self.editor.select(ids);
        self.editor.selection() != before
    }

    fn clear_selection(&mut self) -> bool {
        if self.editor.selection().is_empty() {
            return false;
        }
        // 선택을 옮기던 중이면 그 기준점도 의미가 없다.
        self.reset_command();
        self.editor.select([]);
        true
    }

    /// 하나만 고른 형상의 치수를 바꾸는 명령. 시작점·중심·삽입점은 그대로 둔다.
    fn update_entity(&self, fields: &Fields) -> ApiResult<Command> {
        let kind = fields.text("kind")?;
        let keys: &[&str] = match kind {
            "line" => &["action", "id", "kind", "lengthMm", "angleDeg"],
            "circle" => &["action", "id", "kind", "radiusMm"],
            "rectangle" => &["action", "id", "kind", "widthMm", "heightMm", "rotationDeg"],
            "text" => &["action", "id", "kind", "content", "heightMm", "rotationDeg"],
            "arc" => &["action", "id", "kind", "radiusMm", "startDeg", "sweepDeg"],
            "polyline" => &["action", "id", "kind", "closed"],
            "dimension" => {
                return Err(ApiError {
                    message: "이 객체의 치수는 수정할 수 없습니다".into(),
                    ..malformed(Some("kind"))
                });
            }
            _ => return Err(malformed(Some("kind"))),
        };
        fields.expect(keys)?;
        if matches!(kind, "arc" | "polyline") {
            self.require_plan()?;
        }
        let id = fields.get("id", Value::as_u64)?;
        let current = match self.editor.selection() {
            [only] if *only == id => self.doc().entity(id).map(|e| &e.geometry).ok_or_else(missing_selection)?,
            _ => return Err(missing_selection()),
        };
        if summary::kind(current) != kind {
            return Err(malformed(Some("kind")));
        }
        let geometry = match *current {
            Geometry::Arc { center, radius, start, sweep } => arc(fields, center, radius, start, sweep)?,
            Geometry::Polyline { ref vertices, closed: was } => {
                let closed = fields.flag("closed")?;
                if closed && !was && !current.can_close() {
                    return Err(ApiError::field("closed", "직선만 있으면 정점이 3개 이상 필요합니다"));
                }
                // 마지막 정점의 bulge까지 남겨 다시 닫으면 원래 호가 살아난다.
                let g = Geometry::Polyline { vertices: vertices.clone(), closed };
                g.validate().map_err(|_| ApiError::field("closed", "시작점과 끝점이 같아 닫을 수 없습니다"))?;
                g
            }
            Geometry::Line { a, b } => {
                let old = b - a;
                let length = resized(fields, "lengthMm", old.length(), "길이는 0보다 커야 합니다")?;
                let degrees = fields.number("angleDeg")?;
                let turned = !same(degrees, norm_angle(old.to_angle()).to_degrees());
                let b = match (turned, length != old.length()) {
                    (false, false) => b,
                    (false, true) => a + old.normalize() * length,
                    (true, _) => a + unit(degrees.to_radians()) * length,
                };
                Geometry::Line { a, b }
            }
            Geometry::Circle { center, radius } => Geometry::Circle {
                center,
                radius: resized(fields, "radiusMm", radius, "반지름은 0보다 커야 합니다")?,
            },
            Geometry::Rectangle { center, width, height, rotation: r } => Geometry::Rectangle {
                center,
                width: resized(fields, "widthMm", width, "가로는 0보다 커야 합니다")?,
                height: resized(fields, "heightMm", height, "세로는 0보다 커야 합니다")?,
                rotation: rotation(fields, r)?,
            },
            Geometry::Text { position, height, rotation: r, .. } => {
                let content = fields.text("content")?.replace("\r\n", "\n").replace('\r', "\n");
                if content.trim().is_empty() {
                    return Err(ApiError::field("content", "내용을 입력하세요"));
                }
                Geometry::Text {
                    position,
                    height: resized(fields, "heightMm", height, "글자 높이는 0보다 커야 합니다")?,
                    rotation: rotation(fields, r)?,
                    content,
                }
            }
            _ => return Err(malformed(Some("kind"))),
        };
        Ok(Command::Replace { id, geometry })
    }
}
