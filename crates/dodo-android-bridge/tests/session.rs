//! 터치·치수·도구 흐름을 JSON 계약 수준에서 검사한다.

use dodo_android_bridge::protocol::{ApiError, ErrorCode, TouchEvent};
use dodo_android_bridge::session::{Session, Tool};
use dodo_core::{Geometry, Vec2, json_io, sample};
use serde_json::{Value, json};

#[path = "../../dodo-core/examples/export_dwg_sample.rs"]
mod fixture;

const D: f64 = 2.0;
const OFFSET: f64 = 48.0 * D;

struct Ui {
    s: Session,
    t: i64,
}

fn pointer(id: i32, tool: &str, p: Vec2) -> Value {
    json!({"id": id, "tool": tool, "xPx": p.x, "yPx": p.y, "pressure": 0.5})
}

impl Ui {
    fn new() -> Self {
        let mut s = Session::new(D);
        s.set_viewport(1600, 2400, D);
        Self { s, t: 1_000_000_000 }
    }
    fn blank() -> Self {
        let mut ui = Self::new();
        ui.s.import_document(&json_io::save(&dodo_core::Document::new("빈 도면")).unwrap()).unwrap();
        ui
    }
    fn send(&mut self, action: &str, changed: i32, pointers: &[Value]) -> Result<(), ApiError> {
        self.t += 16_000_000;
        let text =
            json!({"version": 1, "action": action, "changedId": changed, "timeNs": self.t, "pointers": pointers});
        let event = TouchEvent::parse(&text.to_string())?;
        let result = self.s.touch_event(&event);
        self.s.finish(result)
    }
    /// 버튼·스크롤 확장 필드를 함께 보낸다.
    fn send_ext(&mut self, action: &str, p: Value, buttons: u32, scroll: f64) {
        self.t += 16_000_000;
        let changed = if matches!(action, "down" | "up") { p["id"].clone() } else { json!(-1) };
        let text = json!({"version": 1, "action": action, "changedId": changed, "timeNs": self.t,
            "pointers": [p], "scrollY": scroll, "buttonState": buttons});
        let result = self.s.touch_event(&TouchEvent::parse(&text.to_string()).unwrap());
        self.s.finish(result).unwrap();
    }
    fn world(&self, px: Vec2) -> Vec2 {
        self.s.camera().screen_to_world(px, Vec2::new(1600.0, 2400.0))
    }
    /// 탐색이 바꾸면 안 되는 문서 상태.
    fn document_state(&self) -> (usize, Value, Value) {
        let hud = self.s.hud();
        (self.count(), hud["selection"].clone(), hud["docRevision"].clone())
    }
    fn px(&self, x: f64, y: f64) -> Vec2 {
        self.s.camera().world_to_screen(Vec2::new(x, y), Vec2::new(1600.0, 2400.0))
    }
    /// 십자선이 월드 점에 오도록 손가락을 아래로 내려 누른다.
    fn tap(&mut self, x: f64, y: f64) -> Result<(), ApiError> {
        let p = self.px(x, y) + Vec2::new(0.0, OFFSET);
        self.send("down", 0, &[pointer(0, "finger", p)])?;
        self.send("up", 0, &[pointer(0, "finger", p)])
    }
    fn tap_raw(&mut self, x: f64, y: f64) {
        let p = self.px(x, y);
        self.send("down", 0, &[pointer(0, "finger", p)]).unwrap();
        self.send("up", 0, &[pointer(0, "finger", p)]).unwrap();
    }
    fn drag_raw(&mut self, a: Vec2, b: Vec2) {
        self.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
        self.send("move", -1, &[pointer(0, "finger", a.lerp(b, 0.5))]).unwrap();
        self.send("up", 0, &[pointer(0, "finger", b)]).unwrap();
    }
    fn tool(&mut self, name: &str) {
        self.s.set_tool(name).unwrap();
    }
    /// 실패할 수도 있는 도구 선택.
    fn tool_result(&mut self, name: &str) {
        let r = self.s.set_tool(name);
        let _ = self.s.finish(r);
    }
    fn submit(&mut self, field: &str, value: &str) -> Result<(), ApiError> {
        let r = self.s.submit_dimension(field, value);
        self.s.finish(r)
    }
    fn last(&self) -> Geometry {
        self.s.doc().entities().last().unwrap().geometry.clone()
    }
    fn count(&self) -> usize {
        self.s.doc().entities().len()
    }
}

fn line(g: Geometry) -> (Vec2, Vec2) {
    match g {
        Geometry::Line { a, b } => (a, b),
        g => panic!("선이 아님: {g:?}"),
    }
}
fn close(a: Vec2, x: f64, y: f64) {
    assert!(a.distance(Vec2::new(x, y)) < 1e-6, "{a} != ({x}, {y})");
}

#[test]
fn draws_line_with_snap_and_offset_applied_once() {
    let mut ui = Ui::new();
    ui.tool("line");
    ui.tap(60.4, 25.3).unwrap(); // 볼트 홀 중심
    assert_eq!(ui.s.hud()["haptic"]["kind"], "confirm");
    ui.tap(-59.7, 24.8).unwrap();
    let (a, b) = line(ui.last());
    close(a, 60.0, 25.0);
    close(b, -60.0, 25.0);
    // 자유롭게 그린 직후 길이와 각도를 바로잡으면 이력은 하나씩 늘고 선은 하나다.
    let n = ui.count();
    ui.submit("length", "70").unwrap();
    let (_, b) = line(ui.last());
    close(b, -10.0, 25.0);
    ui.submit("angle", "-90").unwrap();
    close(line(ui.last()).1, 60.0, -45.0);
    assert_eq!(ui.count(), n);
    ui.s.undo().unwrap();
    ui.s.undo().unwrap();
    ui.s.undo().unwrap();
    assert_eq!(ui.count(), n - 1);
}

#[test]
fn stylus_has_no_offset_and_rejects_palm() {
    let mut ui = Ui::blank();
    ui.tool("line");
    let (p, q) = (ui.px(3.3, 4.4), ui.px(20.1, 4.4));
    let palm = pointer(9, "finger", Vec2::new(100.0, 2300.0));
    ui.send("hover", -1, &[pointer(1, "stylus", p)]).unwrap();
    assert!((ui.s.hud()["cursor"]["x"].as_f64().unwrap() - 3.3).abs() < 1e-6);
    ui.send("down", 1, &[pointer(1, "stylus", p)]).unwrap();
    ui.send("pointerDown", 9, &[pointer(1, "stylus", p), palm.clone()]).unwrap();
    ui.send("pointerUp", 9, &[pointer(1, "stylus", p), palm.clone()]).unwrap();
    ui.send("up", 1, &[pointer(1, "stylus", p)]).unwrap();
    // 손바닥이 먼저 닿아 있어도 펜이 우선한다.
    ui.send("down", 9, std::slice::from_ref(&palm)).unwrap();
    ui.send("pointerDown", 1, &[palm.clone(), pointer(1, "stylus", q)]).unwrap();
    ui.send("pointerUp", 1, &[palm.clone(), pointer(1, "stylus", q)]).unwrap();
    ui.send("up", 9, &[palm]).unwrap();
    assert_eq!(ui.count(), 1);
    let (a, b) = line(ui.last());
    close(a, 3.3, 4.4);
    close(b, 20.1, 4.4);
}

#[test]
fn two_fingers_navigate_without_committing() {
    let mut ui = Ui::blank();
    ui.tool("line");
    let (a, b) = (Vec2::new(600.0, 1200.0), Vec2::new(1000.0, 1200.0));
    let before = ui.s.camera();
    ui.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
    ui.send("pointerDown", 1, &[pointer(0, "finger", a), pointer(1, "finger", b)]).unwrap();
    assert!(ui.s.hud()["cursor"].is_null(), "두 번째 손가락이 미확정 점을 취소한다");
    let (c, d) = (Vec2::new(400.0, 1300.0), Vec2::new(1200.0, 1300.0));
    ui.send("move", -1, &[pointer(0, "finger", c), pointer(1, "finger", d)]).unwrap();
    ui.send("pointerUp", 1, &[pointer(0, "finger", c), pointer(1, "finger", d)]).unwrap();
    ui.send("move", -1, &[pointer(0, "finger", a)]).unwrap();
    ui.send("up", 0, &[pointer(0, "finger", a)]).unwrap();
    let after = ui.s.camera();
    assert!((after.px_per_mm / before.px_per_mm - 2.0).abs() < 1e-9);
    // 두 손가락 중점 아래의 월드 점이 함께 움직인다.
    let vp = Vec2::new(1600.0, 2400.0);
    let w = before.screen_to_world(Vec2::new(800.0, 1200.0), vp);
    assert!(after.world_to_screen(w, vp).distance(Vec2::new(800.0, 1300.0)) < 1e-6);
    assert_eq!(ui.count(), 0);
    assert_eq!(ui.s.hud()["pending"], false);
    // 취소 이벤트도 확정하지 않는다.
    ui.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
    ui.send("cancel", -1, &[pointer(0, "finger", a)]).unwrap();
    assert_eq!(ui.s.hud()["pending"], false);
}

#[test]
fn precise_input_fields() {
    let mut ui = Ui::blank();
    ui.tool("line");
    assert_eq!(ui.submit("relative", "@5,10").unwrap_err().code, ErrorCode::InvalidDimension);
    ui.submit("absolute", "32,-8").unwrap();
    // 각도는 방향만 고정하고 길이가 확정한다.
    ui.submit("angle", "90").unwrap();
    assert_eq!(ui.count(), 0);
    ui.submit("length", "12.5").unwrap();
    let (a, b) = line(ui.last());
    close(a, 32.0, -8.0);
    close(b, 32.0, 4.5);
    // 이어 그리기의 기준점은 직전 끝점이다.
    ui.submit("relative", "@5,10").unwrap();
    close(line(ui.last()).1, 37.0, 14.5);
    let n = ui.count();
    for (field, value) in [
        ("length", "0"),
        ("length", "-3"),
        ("length", "abc"),
        ("length", "inf"),
        ("angle", "NaN"),
        ("absolute", "3"),
        ("absolute", "3,"),
        ("relative", "@,4"),
        ("height", "0"),
        ("nope", "1"),
    ] {
        let e = ui.submit(field, value).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (ErrorCode::InvalidDimension, Some(field)), "{field}={value}");
    }
    assert_eq!(ui.count(), n);
    assert_eq!(ui.s.hud()["lastError"]["code"], "INVALID_DIMENSION");
}

#[test]
fn circle_arc_rectangle_polyline() {
    let mut ui = Ui::blank();
    ui.tool("circle");
    ui.submit("absolute", "0,0").unwrap();
    ui.submit("length", "7").unwrap();
    assert_eq!(ui.last(), Geometry::Circle { center: Vec2::ZERO, radius: 7.0 });
    ui.submit("length", "9").unwrap();
    assert_eq!(ui.last(), Geometry::Circle { center: Vec2::ZERO, radius: 9.0 });
    ui.tool("arc");
    for p in ["10,0", "0,10", "-10,0"] {
        ui.submit("absolute", p).unwrap();
    }
    assert!(matches!(ui.last(), Geometry::Arc { .. }));
    ui.tool("rectangle");
    ui.submit("absolute", "0,0").unwrap();
    ui.submit("relative", "@30,20").unwrap();
    assert!(matches!(ui.last(), Geometry::Rectangle { width: 30.0, height: 20.0, .. }));
    ui.tool("polyline");
    for p in ["100,0", "120,0", "120,20"] {
        ui.submit("absolute", p).unwrap();
    }
    ui.submit("absolute", "100,0").unwrap();
    assert!(matches!(ui.last(), Geometry::Polyline { closed: true, .. }));
    ui.submit("absolute", "0,50").unwrap();
    ui.submit("absolute", "10,50").unwrap();
    // 도구를 바꾸면 그리던 폴리선을 버리지 않고 확정한다.
    ui.tool("select");
    assert!(matches!(ui.last(), Geometry::Polyline { closed: false, .. }));
}

#[test]
fn select_edit_and_delete() {
    let mut ui = Ui::new();
    let n = ui.count();
    assert_eq!(ui.s.set_tool("move").unwrap_err().code, ErrorCode::NotFound);
    ui.tool("select");
    ui.tap_raw(0.0, 11.0);
    assert_eq!(ui.s.hud()["selection"].as_array().unwrap().len(), 1);
    ui.tool("move");
    ui.tool("select");
    assert_eq!(ui.s.hud()["selection"].as_array().unwrap().len(), 1, "편집 도구에서 돌아와도 선택을 유지한다");
    ui.tool("select");
    assert!(ui.s.hud()["selection"].as_array().unwrap().is_empty(), "다시 고르면 해제한다");
    ui.tap_raw(0.0, 11.0);
    ui.tool("copy");
    ui.submit("absolute", "0,0").unwrap();
    ui.submit("absolute", "0,200").unwrap();
    assert_eq!(ui.count(), n + 1);
    ui.tool("delete");
    assert_eq!(ui.count(), n);
    assert_eq!(ui.s.hud()["haptic"]["kind"], "delete");
    assert_eq!(ui.s.hud()["tool"], "select");
    // 좌→우 Window와 우→좌 Crossing.
    let (a, b) = (ui.px(40.0, 60.0), ui.px(90.0, 10.0));
    ui.drag_raw(a, b);
    let window = ui.s.hud()["selection"].as_array().unwrap().len();
    ui.drag_raw(b, a);
    assert!(ui.s.hud()["selection"].as_array().unwrap().len() > window && window > 0);
}

#[test]
fn offset_trim_fillet_tools() {
    let mut ui = Ui::blank();
    ui.tool("rectangle");
    ui.submit("absolute", "0,0").unwrap();
    ui.submit("absolute", "60,40").unwrap();
    ui.tool("offset");
    ui.submit("length", "5").unwrap();
    ui.tap(30.0, 0.0).unwrap();
    ui.tap(30.0, 15.0).unwrap();
    assert!(matches!(ui.last(), Geometry::Rectangle { width: 50.0, height: 30.0, .. }), "{:?}", ui.last());
    ui.tool("fillet");
    ui.submit("length", "4").unwrap();
    ui.tap(30.0, 0.0).unwrap();
    ui.tap(60.0, 20.0).unwrap();
    assert!(
        ui.s.doc()
            .entities()
            .any(|e| matches!(&e.geometry, Geometry::Polyline { vertices, .. } if vertices.len() == 5))
    );
    ui.tool("line");
    ui.submit("absolute", "30,-20").unwrap();
    ui.submit("absolute", "30,60").unwrap();
    let n = ui.count();
    ui.tool("trim");
    ui.tap(30.0, 20.0).unwrap();
    assert_eq!(ui.count(), n + 1);
}

#[test]
fn measurements() {
    let mut ui = Ui::new();
    ui.tool("area");
    ui.tap(67.0, 25.0).unwrap();
    let v = ui.s.hud()["measure"]["value"].as_f64().unwrap();
    assert!((v - std::f64::consts::PI * 49.0).abs() < 1e-9);
    ui.tool("radius");
    ui.tap(53.0, 25.0).unwrap();
    assert_eq!(ui.s.hud()["measure"]["text"], "R7.00");
    ui.tool("angle");
    ui.tap(40.0, -45.0).unwrap();
    ui.tap(75.0, -38.0).unwrap();
    assert_eq!(ui.s.hud()["measure"]["text"], "135.00°");
    ui.tool("distance");
    ui.submit("absolute", "0,0").unwrap();
    ui.submit("absolute", "30,40").unwrap();
    assert_eq!(ui.s.hud()["measure"]["text"], "50.00");
}

#[test]
fn solid_mode_restores_plan_state() {
    let mut ui = Ui::new();
    ui.tap_raw(0.0, 11.0);
    let (camera, selection) = (ui.s.camera(), ui.s.hud()["selection"].clone());
    ui.s.set_view_mode("3d").unwrap();
    ui.drag_raw(Vec2::new(500.0, 900.0), Vec2::new(700.0, 1000.0));
    // 이어진 높이 변경은 이력 하나다.
    for (i, h) in ["20", "25", "30"].into_iter().enumerate() {
        ui.s.tick(5_000_000_000 + i as i64 * 16_000_000);
        ui.submit("height", h).unwrap();
    }
    let stl = ui.s.export_stl().unwrap();
    assert!(stl.len() > 1000);
    ui.s.set_view_mode("2d").unwrap();
    let hud = ui.s.hud();
    assert_eq!((&hud["selection"], &hud["mode"], &hud["tool"]), (&selection, &json!("2d"), &json!("select")));
    assert_eq!((ui.s.camera(), hud["heightMm"].as_f64()), (camera, Some(30.0)));
    ui.s.undo().unwrap();
    assert_eq!(ui.s.hud()["heightMm"], 18.0);
}

/// 선택은 도면 전체가 유효한 단면이 아닐 때만 돌출 대상을 좁힌다.
#[test]
fn selection_narrows_profile_only_when_needed() {
    let mut ui = Ui::new();
    let whole = ui.s.export_stl().unwrap().len();
    ui.tap_raw(10.0, 11.0);
    assert_eq!(ui.s.export_stl().unwrap().len(), whole);
    ui.tool("line");
    ui.submit("absolute", "200,0").unwrap();
    ui.submit("absolute", "210,0").unwrap();
    ui.tool("select");
    assert_eq!(ui.s.export_stl().unwrap_err().code, ErrorCode::InvalidProfile);
    ui.tap_raw(10.0, 11.0);
    let slot = ui.s.export_stl().unwrap().len();
    assert!(slot < whole);
}

#[test]
fn invalid_profile_is_reported() {
    let mut ui = Ui::blank();
    ui.tool("line");
    ui.submit("absolute", "0,0").unwrap();
    ui.submit("absolute", "9,0").unwrap();
    assert_eq!(ui.s.set_view_mode("3d").unwrap_err().code, ErrorCode::InvalidProfile);
    assert_eq!(ui.s.export_stl().unwrap_err().code, ErrorCode::InvalidProfile);
}

#[test]
fn loupe_opens_after_dwell_and_closes_on_release() {
    let mut ui = Ui::blank();
    ui.tool("line");
    let p = Vec2::new(800.0, 1200.0);
    ui.send("down", 0, &[pointer(0, "finger", p)]).unwrap();
    ui.s.tick(ui.t + 200_000_000);
    assert!(ui.s.hud()["loupe"].is_null());
    ui.s.tick(ui.t + 310_000_000);
    let l = ui.s.hud()["loupe"].clone();
    assert_eq!((l["xPx"].as_f64(), l["yPx"].as_f64()), (Some(800.0 - 152.0), Some(1200.0 - OFFSET - 200.0)));
    ui.send("up", 0, &[pointer(0, "finger", p)]).unwrap();
    assert!(ui.s.hud()["loupe"].is_null());
}

#[test]
fn locking_layers_through_contract() {
    let mut ui = Ui::new();
    assert!(ui.s.toggle_layer(1, "locked", true).unwrap());
    assert!(!ui.s.toggle_layer(1, "locked", true).unwrap(), "이미 목표값이면 바뀌지 않는다");
    ui.tool("line");
    ui.submit("absolute", "0,0").unwrap();
    assert_eq!(ui.submit("absolute", "9,9").unwrap_err().code, ErrorCode::LayerLocked);
    assert_eq!(ui.s.toggle_layer(77, "visible", true).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(ui.s.toggle_layer(-1, "visible", true).unwrap_err().code, ErrorCode::NotFound);
    ui.s.toggle_layer(6, "active", true).unwrap();
    assert_eq!(ui.s.layers()["activeId"], 6);
    assert_eq!(
        ui.s.layers()["layers"][0],
        json!({"id": 1, "name": "외곽", "color": "#DCEAFA", "visible": true, "locked": true,
            "lineType": "continuous", "extrudable": true, "entityCount": ui.s.doc().entities().filter(|e| e.layer == 1).count()})
    );
}

#[test]
fn import_failure_keeps_document() {
    let mut ui = Ui::new();
    let n = ui.count();
    let before = ui.s.hud()["docRevision"].clone();
    assert_eq!(ui.s.import_dxf(b"garbage").unwrap_err().code, ErrorCode::DxfIo);
    let v2 = br#"{"format":"dodocad","version":2}"#;
    assert_eq!(ui.s.import_document(v2).unwrap_err().code, ErrorCode::UnsupportedVersion);
    assert_eq!((ui.count(), ui.s.hud()["docRevision"].clone()), (n, before.clone()));
    let dxf = ui.s.export_dxf().unwrap();
    assert_eq!(ui.s.warnings().len(), 1);
    ui.s.import_dxf(&dxf).unwrap();
    assert_ne!(ui.s.hud()["docRevision"], before);
    assert_eq!(ui.s.hud()["canUndo"], false);
}

fn dwg() -> Vec<u8> {
    let mut source = fixture::sample(acadrust::types::DxfVersion::AC1032).unwrap();
    source.add_entity(acadrust::EntityType::Ray(Default::default())).unwrap();
    acadrust::DwgWriter::write_to_vec(&source).unwrap()
}

#[test]
fn dwg_import_replaces_document_and_history() {
    let mut ui = Ui::new();
    ui.s.set_grid_step(25.0).unwrap();
    ui.s.set_view_mode("3d").unwrap();
    let before = ui.s.hud()["docRevision"].clone();
    ui.s.import_dwg(&dwg()).unwrap();
    let hud = ui.s.hud();
    assert_ne!(hud["docRevision"], before);
    assert_eq!((hud["name"].as_str(), hud["mode"].as_str()), (Some("DWG 도면"), Some("2d")));
    assert_eq!((hud["canUndo"].as_bool(), hud["gridStepMm"].as_f64()), (Some(false), Some(25.0)));
    assert_eq!(ui.count(), 8);
    assert_eq!(ui.s.warnings()[0], "지원하지 않는 객체 1개를 건너뛰었습니다. (RAY 1개)");
    let names = ui.s.layers()["layers"].as_array().unwrap().iter().map(|l| l["name"].clone()).collect::<Vec<_>>();
    assert_eq!(names, [fixture::OUTLINE, fixture::CENTER]);
    // 가져온 도면에서 편집하면 새 이력이 쌓이고 실행 취소로 가져온 상태에 돌아온다.
    let imported = json_io::load(&ui.s.export_document().unwrap()).unwrap();
    ui.s.set_tool("line").unwrap();
    ui.s.submit_dimension("absolute", "0,0").unwrap();
    ui.s.submit_dimension("absolute", "10,0").unwrap();
    assert_eq!(ui.count(), 9);
    ui.s.undo().unwrap();
    assert!(json_io::load(&ui.s.export_document().unwrap()).unwrap().same_content(&imported));
    // 경고는 다음 가져오기의 것으로 바뀐다.
    let dxf = ui.s.export_dxf().unwrap();
    ui.s.import_dxf(&dxf).unwrap();
    assert!(!ui.s.warnings().iter().any(|w| w.contains("RAY")));
}

#[test]
fn dwg_failure_keeps_document_history_and_warnings() {
    let mut ui = Ui::blank();
    ui.s.import_dwg(&dwg()).unwrap();
    ui.s.set_tool("line").unwrap();
    ui.s.submit_dimension("absolute", "0,0").unwrap();
    ui.s.submit_dimension("absolute", "10,0").unwrap();
    let (saved, hud, warnings) = (ui.s.export_document().unwrap(), ui.s.hud(), ui.s.warnings().to_vec());
    let good = dwg();
    for bad in [&b""[..], b"garbage", b"AC1032", b"AC1099 future version", &good[..good.len() / 2]] {
        let e = ui.s.import_dwg(bad).unwrap_err();
        assert_eq!(e.code, ErrorCode::DxfIo);
        assert!(!e.message.is_empty() && !e.message.is_ascii(), "{}", e.message);
    }
    assert_eq!((ui.s.export_document().unwrap(), ui.s.hud(), ui.s.warnings().to_vec()), (saved, hud, warnings));
    ui.s.undo().unwrap();
    assert_eq!(ui.count(), 8);
}

/// PDF는 3D 모드에서도 2D 도면을 담고, 도면 상태를 바꾸지 않으며, 이전 경고를 새 경고로 바꾼다.
#[test]
fn pdf_export_keeps_document_state() {
    let mut ui = Ui::new();
    let state = ui.document_state();
    let flat = ui.s.export_pdf().unwrap();
    assert!(flat.starts_with(b"%PDF-1.4\n") && flat.ends_with(b"%%EOF\n"));
    ui.s.export_dxf().unwrap();
    assert_eq!(ui.s.warnings().len(), 1);
    ui.s.set_view_mode("3d").unwrap();
    assert_eq!(ui.s.export_pdf().unwrap(), flat);
    assert!(ui.s.warnings().is_empty());
    ui.s.set_view_mode("2d").unwrap();
    assert_eq!(ui.document_state(), state);

    // 빈 도면도 유효하며, 한글 도면명은 벡터 글리프로 출력하므로 경고가 없다.
    let mut blank = Ui::blank();
    assert!(blank.s.export_pdf().unwrap().starts_with(b"%PDF-1.4\n"));
    assert!(blank.s.warnings().is_empty(), "{:?}", blank.s.warnings());
}

#[test]
fn event_schema() {
    let parse = |t: &str| TouchEvent::parse(t).map(|_| ()).map_err(|e| e.code);
    let doc = r#"{"version":1,"action":"move","changedId":-1,"timeNs":182000000,"pointers":[{"id":2,"tool":"stylus","xPx":424.5,"yPx":310,"pressure":0.62}]}"#;
    assert_eq!(parse(doc), Ok(()));
    assert_eq!(parse(&doc.replace("\"id\":2", "\"extra\":[1],\"id\":2").replace("stylus", "glove")), Ok(()));
    assert_eq!(parse(&doc.replace("\"version\":1", "\"version\":2")), Err(ErrorCode::UnsupportedVersion));
    assert_eq!(parse(&doc.replace("move", "teleport")), Err(ErrorCode::InvalidEvent));
    assert_eq!(parse(&doc.replace("310", "1e999")), Err(ErrorCode::InvalidEvent));
    assert_eq!(parse("{"), Err(ErrorCode::InvalidEvent));
}

/// 계약에 적힌 HUD 키가 부재 값까지 포함해 항상 존재한다.
#[test]
fn hud_schema() {
    let ui = Ui::new();
    let hud = ui.s.hud();
    assert_eq!((hud["gridStepMm"].as_f64(), &hud["textPrompt"]), (Some(10.0), &Value::Null));
    for key in [
        "mode",
        "tool",
        "unit",
        "cursor",
        "snap",
        "enabledSnaps",
        "selection",
        "dimension",
        "heightMm",
        "canUndo",
        "canRedo",
        "dirty",
        "haptic",
        "lastError",
    ] {
        assert!(hud.get(key).is_some(), "{key}");
    }
    for key in ["cursor", "snap", "dimension", "haptic", "lastError"] {
        assert!(hud[key].is_null(), "{key}");
    }
    assert_eq!(hud["enabledSnaps"][0], "endpoint");
    assert_eq!(sample::bracket().height_mm(), hud["heightMm"].as_f64().unwrap());
}

#[test]
fn text_prompt_places_multiline_text() {
    let mut ui = Ui::blank();
    let submit = |ui: &mut Ui, text: &str, height: f64, angle: f64| {
        let r = ui.s.submit_text(text, height, angle);
        ui.s.finish(r)
    };
    assert_eq!(submit(&mut ui, "가", 5.0, 0.0).unwrap_err().code, ErrorCode::InvalidEvent, "자리 없이는 거부");
    ui.tool("text");
    ui.tap(12.5, -8.0).unwrap();
    let prompt = ui.s.hud()["textPrompt"].clone();
    close(Vec2::new(prompt["x"].as_f64().unwrap(), prompt["y"].as_f64().unwrap()), 12.5, -8.0);
    assert_eq!((prompt["defaultHeightMm"].as_f64(), ui.count()), (Some(5.0), 0));
    // 창이 열린 뒤의 늦은 탭은 자리를 옮기지 않는다.
    ui.tap(30.0, 30.0).unwrap();
    assert_eq!(ui.s.hud()["textPrompt"], prompt);
    for (text, height, angle, field) in [
        (" \n ", 5.0, 0.0, "content"),
        ("가", 0.0, 0.0, "heightMm"),
        ("가", f64::NAN, 0.0, "heightMm"),
        ("가", 5.0, f64::INFINITY, "rotationDeg"),
    ] {
        let e = submit(&mut ui, text, height, angle).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (ErrorCode::InvalidDimension, Some(field)));
    }
    ui.s.toggle_layer(1, "locked", true).unwrap();
    ui.tap(12.5, -8.0).unwrap();
    assert_eq!(submit(&mut ui, "가", 5.0, 0.0).unwrap_err().code, ErrorCode::LayerLocked);
    assert!(!ui.s.hud()["textPrompt"].is_null() && ui.count() == 0, "실패하면 다시 입력할 수 있다");
    ui.s.undo().unwrap();
    assert!(ui.s.hud()["textPrompt"].is_null());

    ui.submit("absolute", "3,4").unwrap();
    submit(&mut ui, "첫째\r\n둘째", 7.0, 90.0).unwrap();
    let expected = Geometry::Text {
        position: Vec2::new(3.0, 4.0),
        height: 7.0,
        rotation: std::f64::consts::FRAC_PI_2,
        content: "첫째\n둘째".into(),
    };
    assert_eq!(ui.last(), expected);
    assert!(ui.s.hud()["textPrompt"].is_null());
    assert_eq!(submit(&mut ui, "가", 5.0, 0.0).unwrap_err().code, ErrorCode::InvalidEvent, "중복 제출");
    ui.s.undo().unwrap();
    assert_eq!(ui.count(), 0);
    ui.s.redo().unwrap();
    assert_eq!(ui.last(), expected);
    // 도구를 바꾸면 자리를 버린다.
    ui.submit("absolute", "0,0").unwrap();
    ui.tool("select");
    assert!(ui.s.hud()["textPrompt"].is_null());
}

fn circle(ui: &Ui) -> (Vec2, f64) {
    match ui.last() {
        Geometry::Circle { center, radius } => (center, radius),
        g => panic!("원이 아님: {g:?}"),
    }
}
/// 중심 (4,7), 반지름 2인 원 하나를 선택한 상태.
fn with_circle() -> Ui {
    let mut ui = Ui::blank();
    ui.tool("circle");
    ui.submit("absolute", "4,7").unwrap();
    ui.submit("length", "2").unwrap();
    ui.tool("select");
    ui.tap_raw(6.0, 7.0);
    ui
}

#[test]
fn scale_by_value_and_by_drag_agree() {
    let mut ui = with_circle();
    ui.tool("scale");
    assert_eq!(ui.submit("scale", "1.5").unwrap_err().field.as_deref(), Some("scale"), "기준점이 먼저다");
    ui.submit("absolute", "2,3").unwrap();
    let before = ui.s.hud();
    assert!(before["badge"].is_object() && before["pending"] == true);
    for bad in ["0", "-1", "NaN", "inf", "x"] {
        let e = ui.submit("scale", bad).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (ErrorCode::InvalidDimension, Some("scale")), "{bad}");
    }
    assert_eq!(ui.s.hud()["docRevision"], before["docRevision"]);
    ui.submit("scale", "1.5").unwrap();
    close(circle(&ui).0, 5.0, 9.0);
    assert_eq!(circle(&ui).1, 3.0);
    ui.s.undo().unwrap();
    close(circle(&ui).0, 4.0, 7.0);
    ui.s.redo().unwrap();
    close(circle(&ui).0, 5.0, 9.0);
    ui.s.undo().unwrap();

    ui.submit("absolute", "2,3").unwrap();
    let revision = ui.s.hud()["docRevision"].clone();
    let pen = |ui: &Ui, x, y| [pointer(1, "stylus", ui.px(x, y))];
    // 기준점 바로 위에서 시작하거나 끌지 않으면 확정하지 않는다.
    for end in [(2.0, 3.0), (42.0, 3.0)] {
        let (p, q) = (pen(&ui, 2.0, 3.0), pen(&ui, end.0, end.1));
        ui.send("down", 1, &p).unwrap();
        ui.send("move", -1, &q).unwrap();
        assert_eq!(ui.send("up", 1, &q).unwrap_err().field.as_deref(), Some("scale"));
    }
    let (p, q) = (pen(&ui, 42.0, 3.0), pen(&ui, 62.0, 3.0));
    ui.send("down", 1, &p).unwrap();
    ui.send("move", -1, &q).unwrap();
    assert_eq!(ui.s.hud()["dimension"], json!({"field": "scale", "value": "1.500"}));
    let ghosts = ui.s.with_frame(|f| match f {
        dodo_render::Frame::Plan(s) => (s.overlay.ghost.clone(), s.overlay.base_point),
        _ => panic!(),
    });
    let [Geometry::Circle { center, .. }] = ghosts.0[..] else { panic!("{ghosts:?}") };
    close(center, 5.0, 9.0);
    close(ghosts.1.unwrap(), 2.0, 3.0);
    assert_eq!(ui.s.hud()["docRevision"], revision, "미리보기는 문서를 바꾸지 않는다");
    ui.send("up", 1, &q).unwrap();
    close(circle(&ui).0, 5.0, 9.0);
    assert!((circle(&ui).1 - 3.0).abs() < 1e-9);
}

#[test]
fn mirror_by_two_points() {
    let mut ui = Ui::blank();
    ui.tool("circle");
    ui.submit("absolute", "5,7").unwrap();
    ui.submit("length", "2").unwrap();
    // 선택 없이 시작하면 형상부터 고른다.
    ui.tool("mirror");
    assert!(ui.submit("absolute", "0,0").is_err());
    ui.tap(7.0, 7.0).unwrap();
    assert_eq!(ui.s.hud()["selection"].as_array().unwrap().len(), 1);
    assert_eq!(ui.s.hud()["pending"], false, "고르는 탭은 축을 지정하지 않는다");
    ui.submit("absolute", "2,0").unwrap();
    assert_eq!(ui.submit("absolute", "2,0").unwrap_err().code, ErrorCode::InvalidDimension);
    assert_eq!(ui.s.hud()["pending"], true, "같은 점이면 둘째 점을 다시 받는다");
    let hover = [pointer(1, "stylus", ui.px(2.0, 40.0))];
    ui.send("hover", -1, &hover).unwrap();
    let (ghost, axis) = ui.s.with_frame(|f| match f {
        dodo_render::Frame::Plan(s) => (s.overlay.ghost.clone(), s.overlay.axis),
        _ => panic!(),
    });
    assert!(matches!(ghost[..], [Geometry::Circle { .. }]) && axis.is_some());
    let n = ui.count();
    ui.submit("absolute", "2,30").unwrap();
    close(circle(&ui).0, -1.0, 7.0);
    assert_eq!(ui.count(), n, "복제본을 남기지 않는다");
    ui.s.undo().unwrap();
    close(circle(&ui).0, 5.0, 7.0);
}

/// 두 손가락으로 바뀐 제스처와 도구 변경은 원본을 그대로 둔다.
#[test]
fn transforms_are_cancelled_cleanly() {
    for tool in ["scale", "mirror"] {
        let mut ui = with_circle();
        ui.tool(tool);
        ui.submit("absolute", "2,3").unwrap();
        let revision = ui.s.hud()["docRevision"].clone();
        let (a, b, c) = (ui.px(42.0, 3.0), ui.px(62.0, 9.0), ui.px(0.0, 0.0));
        ui.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
        ui.send("move", -1, &[pointer(0, "finger", b)]).unwrap();
        ui.send("pointerDown", 1, &[pointer(0, "finger", b), pointer(1, "finger", c)]).unwrap();
        ui.send("pointerUp", 1, &[pointer(0, "finger", b), pointer(1, "finger", c)]).unwrap();
        ui.send("up", 0, &[pointer(0, "finger", b)]).unwrap();
        ui.tool("select");
        let ghosts = ui.s.with_frame(|f| match f {
            dodo_render::Frame::Plan(s) => s.overlay.ghost.len() + usize::from(s.overlay.base_point.is_some()),
            _ => panic!(),
        });
        assert_eq!((&ui.s.hud()["docRevision"], ghosts), (&revision, 0), "{tool}");
        close(circle(&ui).0, 4.0, 7.0);
    }
}

#[test]
fn layers_can_be_added_and_deleted() {
    let mut ui = Ui::new();
    let palette = ["#DCEAFA", "#71CEFF", "#F1B971", "#50E4CF", "#ACBBD0", "#C19AFF", "#EB96CF", "#FFF28C"];
    for (i, color) in palette.into_iter().enumerate() {
        assert!(ui.s.add_layer(&format!(" 새 레이어 {i} "), color).unwrap());
        let state = ui.s.layers();
        let last = state["layers"].as_array().unwrap().last().unwrap().clone();
        assert_eq!((&last["color"], &last["name"]), (&json!(color), &json!(format!("새 레이어 {i}"))));
        assert_eq!(state["activeId"], last["id"]);
    }
    let (n, revision) = (ui.count(), ui.s.hud()["docRevision"].clone());
    for (name, color, field) in [(" ", "#FFFFFF", "name"), ("외곽", "#FFFFFF", "name"), ("새", "red", "colorHex")] {
        let e = ui.s.add_layer(name, color).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (ErrorCode::InvalidDimension, Some(field)));
    }
    for id in [-1, 0, 999] {
        assert_eq!(ui.s.delete_layer(id).unwrap_err().code, ErrorCode::NotFound);
    }
    assert_eq!(ui.s.hud()["docRevision"], revision);
    let ids: Vec<i64> = ui.s.layers()["layers"].as_array().unwrap().iter().map(|l| l["id"].as_i64().unwrap()).collect();
    for id in &ids[1..] {
        assert!(ui.s.delete_layer(*id).unwrap());
    }
    assert_eq!((ui.count(), ui.s.layers()["activeId"].as_i64()), (n, Some(ids[0])));
    let revision = ui.s.hud()["docRevision"].clone();
    assert_eq!(ui.s.delete_layer(ids[0]).unwrap_err().code, ErrorCode::InvalidDimension);
    assert_eq!(ui.s.hud()["docRevision"], revision);
    ui.s.undo().unwrap();
    assert_eq!(ui.s.layers()["layers"].as_array().unwrap().len(), 2);
}

#[test]
fn grid_step_updates_snap_hud_and_frames() {
    let mut ui = Ui::blank();
    ui.s.toggle_snap("grid", true).unwrap();
    ui.tool("line");
    for step in [1.0, 5.0, 10.0, 50.0, 25.0] {
        ui.s.set_grid_step(step).unwrap();
        assert_eq!(ui.s.hud()["gridStepMm"].as_f64(), Some(step));
    }
    assert!(!ui.s.set_grid_step(25.0).unwrap());
    let hover = [pointer(1, "stylus", ui.px(24.0, -26.0))];
    ui.send("hover", -1, &hover).unwrap();
    let cursor = ui.s.hud()["cursor"].clone();
    close(Vec2::new(cursor["x"].as_f64().unwrap(), cursor["y"].as_f64().unwrap()), 25.0, -25.0);
    ui.s.set_grid_step(10.0).unwrap();
    assert!(ui.s.hud()["snap"].is_null(), "간격을 바꾸면 이전 후보를 비운다");
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(ui.s.set_grid_step(bad).unwrap_err().field.as_deref(), Some("stepMm"));
    }
    assert_eq!(ui.s.hud()["canUndo"], false);
    // 3D 바닥도 같은 간격을 쓰고, DXF를 열어도 쓰던 간격을 이어 간다.
    let mut ui = Ui::new();
    ui.s.set_grid_step(25.0).unwrap();
    ui.s.set_view_mode("3d").unwrap();
    let step = ui.s.with_frame(|f| match f {
        dodo_render::Frame::Solid(s) => s.grid_step_mm,
        _ => panic!(),
    });
    assert_eq!(step, 25.0);
    let dxf = ui.s.export_dxf().unwrap();
    ui.s.import_dxf(&dxf).unwrap();
    assert_eq!(ui.s.hud()["gridStepMm"].as_f64(), Some(25.0));
}

// ── v0.3 주변기기 입력 ──────────────────────────────────────────

fn parse_error(text: &str) -> ErrorCode {
    TouchEvent::parse(text).unwrap_err().code
}

#[test]
fn touch_extensions_are_optional_and_validated() {
    let old = TouchEvent::parse(
        r#"{"version":1,"action":"down","changedId":0,"timeNs":1,"pointers":[{"id":0,"tool":"mouse","xPx":1,"yPx":2}]}"#,
    )
    .unwrap();
    assert_eq!((old.scroll_y, old.button_state), (0.0, 0));
    // 요청서의 두 예시와 알 수 없는 추가 키.
    let scroll = TouchEvent::parse(
        r#"{"version":1,"action":"scroll","changedId":-1,"timeNs":123000000,"pointers":[{"id":0,"tool":"mouse","xPx":224.5,"yPx":170.0,"pressure":0}],"scrollY":1.0,"buttonState":0,"later":[1]}"#,
    )
    .unwrap();
    assert_eq!(scroll.scroll_y, 1.0);
    let drag = TouchEvent::parse(
        r#"{"version":1,"action":"move","changedId":-1,"timeNs":125000000,"pointers":[{"id":3,"tool":"stylus","xPx":226,"yPx":174,"pressure":0.3}],"buttonState":32}"#,
    )
    .unwrap();
    assert!(drag.navigates(&drag.pointers[0]));

    let event = |version: u32, pointers: &str, extra: &str| {
        format!(
            r#"{{"version":{version},"action":"scroll","changedId":-1,"timeNs":1,"pointers":[{pointers}],{extra}}}"#
        )
    };
    let mouse = r#"{"id":0,"tool":"mouse","xPx":1,"yPx":2}"#;
    assert!(TouchEvent::parse(&event(1, mouse, r#""buttonState":4294967295"#)).is_ok());
    for extra in [
        r#""scrollY":"1""#,
        r#""scrollY":null"#,
        r#""scrollY":1e999"#,
        r#""buttonState":-1"#,
        r#""buttonState":4294967296"#,
        r#""buttonState":1.5"#,
    ] {
        assert_eq!(parse_error(&event(1, mouse, extra)), ErrorCode::InvalidEvent, "{extra}");
    }
    assert_eq!(parse_error(&event(1, "", r#""scrollY":1"#)), ErrorCode::InvalidEvent, "커서 없는 스크롤");
    assert_eq!(parse_error(&event(2, "", r#""scrollY":"x""#)), ErrorCode::UnsupportedVersion);
}

#[test]
fn scroll_zooms_about_cursor_without_editing() {
    let mut ui = Ui::new();
    let before = ui.document_state();
    let at = Vec2::new(310.0, 1777.0);
    for amount in [1.0, -1.0, 0.25, -0.25] {
        let (anchor, scale) = (ui.world(at), ui.s.camera().px_per_mm);
        ui.send_ext("scroll", pointer(0, "mouse", at), 0, amount);
        assert!((ui.s.camera().px_per_mm / scale - (0.15 * amount).exp()).abs() < 1e-9);
        assert!(ui.px(anchor.x, anchor.y).distance(at) < 1e-6);
    }
    let camera = ui.s.camera();
    ui.send_ext("scroll", pointer(0, "mouse", at), 0, 0.0);
    assert_eq!(ui.s.camera(), camera);
    for amount in [1e9, -1e9] {
        ui.send_ext("scroll", pointer(0, "mouse", at), 0, amount);
        assert!(ui.s.camera().is_valid(), "배율 한계를 지킨다");
    }
    // 다른 동작의 scrollY는 무시한다.
    let camera = ui.s.camera();
    ui.send_ext("hover", pointer(0, "mouse", at), 0, 5.0);
    assert_eq!(ui.s.camera(), camera);
    assert_eq!(ui.document_state(), before);
}

#[test]
fn scroll_does_not_disturb_a_stroke() {
    let mut ui = Ui::blank();
    ui.tool("line");
    let (p, q) = (ui.px(3.3, 4.4), ui.px(20.1, 4.4));
    ui.send_ext("down", pointer(0, "mouse", p), 1, 0.0);
    let camera = ui.s.camera();
    ui.send_ext("scroll", pointer(0, "mouse", p), 1, 3.0);
    assert_eq!(ui.s.camera(), camera);
    ui.send_ext("up", pointer(0, "mouse", p), 0, 0.0);
    ui.send_ext("down", pointer(0, "mouse", q), 1, 0.0);
    ui.send_ext("up", pointer(0, "mouse", q), 0, 0.0);
    let (a, b) = line(ui.last());
    close(a, 3.3, 4.4);
    close(b, 20.1, 4.4);
}

#[test]
fn navigation_buttons_pan_and_never_commit() {
    let (a, b) = (Vec2::new(500.0, 900.0), Vec2::new(620.0, 850.0));
    for (tool, buttons) in [("mouse", 0x02), ("mouse", 0x04), ("mouse", 0x03), ("stylus", 0x20), ("stylus", 0x40)] {
        let mut ui = Ui::blank();
        ui.tool("line");
        let before = ui.document_state();
        let grabbed = ui.world(a);
        ui.send_ext("down", pointer(0, tool, a), buttons, 0.0);
        ui.send_ext("move", pointer(0, tool, b), buttons, 0.0);
        assert!(ui.px(grabbed.x, grabbed.y).distance(b) < 1e-6, "잡은 점이 커서를 따른다: {buttons:#x}");
        // 버튼을 먼저 놓으면 더 움직이지도, 점을 찍지도 않는다.
        let camera = ui.s.camera();
        ui.send_ext("move", pointer(0, tool, a), 0, 0.0);
        assert_eq!(ui.s.camera(), camera);
        ui.send_ext("up", pointer(0, tool, a), 0, 0.0);
        assert_eq!(ui.document_state(), before);
        assert_eq!(ui.s.hud()["pending"], false);
        // 다음 일반 입력은 정상으로 돌아온다.
        for x in [0.0, 20.0] {
            let p = ui.px(x, 0.0);
            ui.send_ext("down", pointer(0, tool, p), u32::from(tool == "mouse"), 0.0);
            ui.send_ext("up", pointer(0, tool, p), 0, 0.0);
        }
        assert_eq!(ui.count(), 1);
    }
}

#[test]
fn button_pressed_mid_stroke_cancels_it() {
    for ending in ["up", "cancel"] {
        let mut ui = Ui::new();
        let before = ui.document_state();
        let (a, b) = (Vec2::new(100.0, 700.0), Vec2::new(1500.0, 1900.0));
        ui.send_ext("down", pointer(0, "stylus", a), 0, 0.0);
        ui.send_ext("move", pointer(0, "stylus", b), 0, 0.0);
        let camera = ui.s.camera();
        ui.send_ext("move", pointer(0, "stylus", b), 0x20, 0.0);
        assert_eq!(ui.s.camera(), camera, "진입 순간에는 튀지 않는다");
        ui.send_ext("move", pointer(0, "stylus", a), 0x20, 0.0);
        assert_ne!(ui.s.camera(), camera);
        ui.send_ext(ending, pointer(0, "stylus", a), 0, 0.0);
        assert_eq!(ui.document_state(), before, "선택 상자를 확정하지 않는다");
    }
    // 이동 없이 떼는 순간에만 버튼이 보여도 확정하지 않는다.
    let mut ui = Ui::blank();
    ui.tool("line");
    ui.send_ext("down", pointer(0, "stylus", Vec2::new(500.0, 900.0)), 0, 0.0);
    ui.send_ext("up", pointer(0, "stylus", Vec2::new(500.0, 900.0)), 0x20, 0.0);
    assert_eq!(ui.s.hud()["pending"], false);
}

#[test]
fn other_buttons_and_fingers_keep_drawing() {
    for (tool, buttons) in [("mouse", 0x01), ("mouse", 0x08), ("mouse", 0x10), ("finger", 0x02)] {
        let mut ui = Ui::blank();
        ui.tool("line");
        let camera = ui.s.camera();
        let p = Vec2::new(500.0, 900.0);
        ui.send_ext("down", pointer(0, tool, p), buttons, 0.0);
        ui.send_ext("up", pointer(0, tool, p), 0, 0.0);
        assert_eq!(ui.s.hud()["pending"], true, "{tool} {buttons:#x}");
        assert_eq!(ui.s.camera(), camera);
    }
}

#[test]
fn palm_does_not_interrupt_button_navigation() {
    let mut ui = Ui::blank();
    let (a, b) = (Vec2::new(500.0, 900.0), Vec2::new(560.0, 960.0));
    let palm = pointer(9, "finger", Vec2::new(1400.0, 2200.0));
    let grabbed = ui.world(a);
    ui.send_ext("down", pointer(1, "stylus", a), 0x20, 0.0);
    ui.send("pointerDown", 9, &[pointer(1, "stylus", a), palm.clone()]).unwrap();
    ui.send("pointerUp", 9, &[pointer(1, "stylus", a), palm]).unwrap();
    ui.send_ext("move", pointer(1, "stylus", b), 0x20, 0.0);
    assert!(ui.px(grabbed.x, grabbed.y).distance(b) < 1e-6);
}

#[test]
fn solid_view_orbits_with_buttons_and_zooms_with_scroll() {
    let mut ui = Ui::new();
    ui.s.set_view_mode("3d").unwrap();
    let before = ui.document_state();
    let at = Vec2::new(500.0, 900.0);
    ui.send_ext("scroll", pointer(0, "mouse", at), 0, 1.0);
    let near = ui.s.camera_3d().unwrap();
    ui.send_ext("scroll", pointer(0, "mouse", at), 0, -1.0);
    let far = ui.s.camera_3d().unwrap();
    assert!((far.distance / near.distance - 0.15f64.exp()).abs() < 1e-9);
    ui.send_ext("down", pointer(0, "mouse", at), 0x04, 0.0);
    ui.send_ext("move", pointer(0, "mouse", at + Vec2::new(80.0, 0.0)), 0x04, 0.0);
    ui.send_ext("up", pointer(0, "mouse", at), 0, 0.0);
    assert_eq!(ui.s.hud()["viewPreset"], Value::Null);
    let turned = ui.s.camera_3d().unwrap();
    assert_ne!(turned.yaw, far.yaw);
    assert_eq!((turned.target, turned.distance), (far.target, far.distance), "팬이 아니라 오빗이다");
    assert_eq!(ui.document_state(), before);
}

#[test]
fn docked_layout_fits_whole_surface_and_resize_keeps_view() {
    let mut ui = Ui::new();
    let overlaid = ui.s.camera();
    ui.s.set_view_mode("barsOutside").unwrap();
    assert_eq!(ui.s.camera(), overlaid, "배치를 알리는 것만으로 시점이 바뀌지 않는다");
    assert_eq!(ui.s.hud()["mode"], "2d");
    ui.s.set_viewport(1520, 1000, D);
    assert_eq!(ui.s.camera(), overlaid, "도크를 여닫아도 중심과 줌을 유지한다");
    ui.tool("fit");
    let docked = ui.s.camera();
    ui.s.set_view_mode("barsOverlay").unwrap();
    ui.tool("fit");
    assert!(docked.px_per_mm > ui.s.camera().px_per_mm, "막대가 밖에 있으면 더 크게 맞춘다");
}

// ── PDF 영역 지정과 출력 옵션 ────────────────────────────────────

/// 확정된 영역 `[minX, minY, maxX, maxY, widthMm, heightMm]`.
fn pdf_region(ui: &Ui) -> Option<[f64; 6]> {
    let hud = ui.s.hud();
    let r = hud.as_object().unwrap().get("pdfRegion").expect("키는 항상 있다").clone();
    (!r.is_null())
        .then(|| ["minX", "minY", "maxX", "maxY", "widthMm", "heightMm"].map(|k| r[k].as_f64().expect("숫자 6개")))
}

fn assert_region(ui: &Ui, expected: [f64; 6]) {
    let actual = pdf_region(ui).expect("확정된 영역");
    assert!(actual.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-6), "{actual:?} != {expected:?}");
}

/// 렌더러에 넘기는 PDF 영역 오버레이. 객체 선택 상자와 함께 그리지 않는다.
fn capture_overlay(ui: &mut Ui) -> Option<dodo_render::PdfCaptureOverlay> {
    ui.s.with_frame(|f| match f {
        dodo_render::Frame::Plan(s) => {
            assert!(s.overlay.selection_box.is_none());
            s.overlay.pdf_capture
        }
        _ => panic!("2D가 아님"),
    })
}

/// 오버레이의 좌상단과 우하단(px).
fn frame_px(ui: &mut Ui) -> Option<(Vec2, Vec2)> {
    capture_overlay(ui).map(|c| (c.min_px, c.max_px))
}

fn capture(ui: &mut Ui, a: (f64, f64), b: (f64, f64)) {
    ui.tool("pdfArea");
    let (a, b) = (ui.px(a.0, a.1), ui.px(b.0, b.1));
    ui.drag_raw(a, b);
}

const REGION: [f64; 6] = [-60.0, -40.0, 60.0, 40.0, 120.0, 80.0];

#[test]
fn every_tool_name_round_trips() {
    assert_eq!(Tool::ALL.len(), 26);
    for (tool, name) in Tool::ALL {
        assert_eq!((Tool::parse(name), tool.name()), (Some(tool), name));
    }
    assert_eq!(Tool::parse("pdfArea"), Some(Tool::PdfArea));
}

#[test]
fn pdf_area_drag_works_in_every_direction() {
    for (a, b) in [
        ((-60.0, -40.0), (60.0, 40.0)),
        ((60.0, 40.0), (-60.0, -40.0)),
        ((-60.0, 40.0), (60.0, -40.0)),
        ((60.0, -40.0), (-60.0, 40.0)),
    ] {
        let mut ui = Ui::new();
        ui.tap_raw(60.0, 25.0);
        let before = ui.document_state();
        ui.tool("pdfArea");
        assert_eq!((pdf_region(&ui), ui.s.hud()["pending"].clone()), (None, json!(false)));
        assert!(ui.s.hud()["pdfDraftSize"].is_null() && frame_px(&mut ui).is_none());

        let (p, q) = (ui.px(a.0, a.1), ui.px(b.0, b.1));
        ui.send("down", 0, &[pointer(0, "finger", p)]).unwrap();
        ui.send("move", -1, &[pointer(0, "finger", q)]).unwrap();
        let hud = ui.s.hud();
        assert!(hud["pdfRegion"].is_null(), "떼기 전에는 확정하지 않는다");
        assert_eq!(hud["pending"], true);
        assert!((hud["pdfDraftSize"]["widthMm"].as_f64().unwrap() - 120.0).abs() < 1e-6);
        assert!((hud["pdfDraftSize"]["heightMm"].as_f64().unwrap() - 80.0).abs() < 1e-6);
        assert!(hud["cursor"].is_null() && hud["badge"].is_null(), "스냅과 치수 배지를 쓰지 않는다");
        let (s, e) = frame_px(&mut ui).unwrap();
        assert!(s.distance(p.min(q)) < 1e-6 && e.distance(p.max(q)) < 1e-6, "끄는 방향과 관계없이 정렬한다");
        assert!(!capture_overlay(&mut ui).unwrap().confirmed);
        ui.send("up", 0, &[pointer(0, "finger", q)]).unwrap();

        assert_region(&ui, REGION);
        assert!(capture_overlay(&mut ui).unwrap().confirmed);
        let hud = ui.s.hud();
        assert_eq!((hud["tool"].clone(), hud["pending"].clone()), (json!("pdfArea"), json!(true)));
        assert!(hud["pdfDraftSize"].is_null());
        assert_eq!(ui.document_state(), before, "객체 선택과 이력은 그대로다");
    }
}

#[test]
fn pdf_area_two_taps_survive_navigation() {
    let mut ui = Ui::new();
    ui.tool("pdfArea");
    ui.tap_raw(60.0, -40.0);
    assert_eq!((pdf_region(&ui), ui.s.hud()["pending"].clone()), (None, json!(true)));
    let (s, e) = frame_px(&mut ui).expect("첫 점 표시");
    assert!(s == e && s.distance(ui.px(60.0, -40.0)) < 1e-6 && !capture_overlay(&mut ui).unwrap().confirmed);
    // 확대·이동 뒤에도 첫 점은 도면의 같은 자리에 있다.
    ui.send_ext("scroll", pointer(0, "mouse", Vec2::new(300.0, 700.0)), 0, -2.0);
    ui.tool("fit");
    ui.tap_raw(-60.0, 40.0);
    assert_region(&ui, REGION);
    // 첫 점을 찍은 뒤 끌면 첫 점과 뗀 자리로 확정한다.
    ui.tool("pdfArea");
    ui.tap_raw(-60.0, -40.0);
    let (a, b) = (ui.px(0.0, 0.0), ui.px(60.0, 40.0));
    ui.drag_raw(a, b);
    assert_region(&ui, REGION);
}

#[test]
fn pdf_area_pinch_discards_only_the_drag() {
    let mut ui = Ui::new();
    ui.tool("pdfArea");
    ui.tap_raw(-60.0, -40.0);
    let (a, b) = (Vec2::new(600.0, 1200.0), Vec2::new(1000.0, 1200.0));
    let camera = ui.s.camera();
    ui.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
    ui.send("move", -1, &[pointer(0, "finger", a + Vec2::splat(90.0))]).unwrap();
    assert!(!ui.s.hud()["pdfDraftSize"].is_null());
    ui.send("pointerDown", 1, &[pointer(0, "finger", a), pointer(1, "finger", b)]).unwrap();
    assert!(ui.s.hud()["pdfDraftSize"].is_null());
    let (c, d) = (Vec2::new(500.0, 1300.0), Vec2::new(1100.0, 1300.0));
    ui.send("move", -1, &[pointer(0, "finger", c), pointer(1, "finger", d)]).unwrap();
    ui.send("pointerUp", 1, &[pointer(0, "finger", c), pointer(1, "finger", d)]).unwrap();
    ui.send("move", -1, &[pointer(0, "finger", a)]).unwrap();
    ui.send("up", 0, &[pointer(0, "finger", a)]).unwrap();
    assert!(ui.s.camera().px_per_mm > camera.px_per_mm);
    assert_eq!((pdf_region(&ui), ui.s.hud()["pending"].clone()), (None, json!(true)), "첫 점은 남는다");
    // 취소된 입력도 점을 찍지 않는다.
    ui.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
    ui.send("cancel", -1, &[pointer(0, "finger", a)]).unwrap();
    assert_eq!(pdf_region(&ui), None);
    ui.tap_raw(60.0, 40.0);
    assert_region(&ui, REGION);
}

#[test]
fn confirmed_pdf_region_is_reprojected_and_one_finger_pans() {
    let mut ui = Ui::new();
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    let matches_camera = |ui: &mut Ui| {
        let (s, e) = frame_px(ui).unwrap();
        // 화면에서는 월드의 위쪽(+Y)이 작은 값이다.
        s.distance(ui.px(-60.0, 40.0)) < 1e-6 && e.distance(ui.px(60.0, -40.0)) < 1e-6
    };
    assert!(matches_camera(&mut ui));
    let first = frame_px(&mut ui).unwrap();
    ui.send_ext("scroll", pointer(0, "mouse", Vec2::new(300.0, 700.0)), 0, 2.0);
    assert!(matches_camera(&mut ui) && frame_px(&mut ui).unwrap() != first);
    let grabbed = ui.world(Vec2::new(500.0, 900.0));
    ui.drag_raw(Vec2::new(500.0, 900.0), Vec2::new(620.0, 1040.0));
    assert!(ui.px(grabbed.x, grabbed.y).distance(Vec2::new(620.0, 1040.0)) < 1e-6);
    ui.tap_raw(0.0, 0.0);
    ui.s.set_viewport(2400, 1600, D);
    ui.s.set_viewport(1600, 2400, D);
    assert!(matches_camera(&mut ui));
    assert_region(&ui, REGION);
}

#[test]
fn pdf_area_retry_leave_and_replace_clear_the_region() {
    let mut ui = Ui::new();
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    ui.tool("fit");
    assert_region(&ui, REGION);
    let camera = ui.s.camera();
    ui.tool("pdfArea");
    assert_eq!((pdf_region(&ui), ui.s.hud()["pending"].clone()), (None, json!(false)), "다시 지정");
    assert_eq!(ui.s.camera(), camera, "배율은 그대로다");

    for leave in ["select", "line"] {
        capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
        ui.tool(leave);
        assert_eq!((pdf_region(&ui), ui.s.hud()["pending"].clone()), (None, json!(false)));
        assert!(frame_px(&mut ui).is_none());
    }
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    let document = ui.s.export_document().unwrap();
    ui.s.import_document(&document).unwrap();
    assert_eq!((pdf_region(&ui), ui.s.hud()["tool"].clone()), (None, json!("select")));

    // 실패한 가져오기는 영역을 지우지 않는다.
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    assert!(ui.s.import_document(b"{").is_err());
    assert_region(&ui, REGION);
}

#[test]
fn pdf_area_enters_plan_from_solid_and_restores_plan_tool() {
    let mut ui = Ui::new();
    ui.tool("circle");
    ui.s.set_view_mode("3d").unwrap();
    ui.tool("pdfArea");
    assert_eq!((ui.s.hud()["mode"].clone(), ui.s.hud()["tool"].clone()), (json!("2d"), json!("pdfArea")));
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    ui.s.set_view_mode("3d").unwrap();
    assert_eq!(pdf_region(&ui), None);
    ui.s.set_view_mode("2d").unwrap();
    assert_eq!(ui.s.hud()["tool"], "circle", "영역 지정 대신 원래 도구를 되살린다");
}

#[test]
fn degenerate_pdf_area_is_rejected_and_starts_over() {
    let mut ui = Ui::new();
    ui.tool("pdfArea");
    ui.tap_raw(10.0, 10.0);
    let p = ui.px(10.0, 10.0);
    ui.send("down", 0, &[pointer(0, "finger", p)]).unwrap();
    let error = ui.send("up", 0, &[pointer(0, "finger", p)]).unwrap_err();
    assert_eq!(error.message, "영역이 너무 작습니다. 더 넓게 지정하세요");
    assert_eq!((pdf_region(&ui), ui.s.hud()["pending"].clone()), (None, json!(false)));
    // 높이가 없는 가로 드래그.
    let q = p + Vec2::new(200.0, 0.0);
    ui.send("down", 0, &[pointer(0, "finger", p)]).unwrap();
    ui.send("move", -1, &[pointer(0, "finger", q)]).unwrap();
    assert!(ui.send("up", 0, &[pointer(0, "finger", q)]).is_err());
    assert_eq!(pdf_region(&ui), None);
}

/// 객체 선택 상자는 PDF 오버레이와 따로 전달된다.
#[test]
fn selection_box_and_pdf_capture_are_separate() {
    let mut ui = Ui::new();
    let (a, b) = (ui.px(-100.0, 70.0), ui.px(0.0, 0.0));
    ui.send("down", 0, &[pointer(0, "finger", a)]).unwrap();
    ui.send("move", -1, &[pointer(0, "finger", b)]).unwrap();
    ui.s.with_frame(|f| match f {
        dodo_render::Frame::Plan(s) => {
            let shown = s.overlay.selection_box.expect("선택 상자");
            assert!(shown.start_px == a && shown.end_px == b && s.overlay.pdf_capture.is_none());
        }
        _ => panic!("2D가 아님"),
    });
}

#[test]
fn hud_reports_zoom_and_total_entity_count() {
    let mut ui = Ui::new();
    let read = |ui: &Ui| {
        let hud = ui.s.hud();
        (hud["zoomPxPerMm"].as_f64().unwrap(), hud["entityCount"].as_u64().unwrap() as usize)
    };
    let (zoom, count) = read(&ui);
    assert_eq!((zoom, count), (ui.s.camera().px_per_mm, ui.count()));
    assert!(zoom.is_finite() && zoom > 0.0 && count > 0);
    ui.send_ext("scroll", pointer(0, "mouse", Vec2::new(300.0, 700.0)), 0, 1.0);
    assert_eq!(read(&ui).0, ui.s.camera().px_per_mm);
    assert!(read(&ui).0 > zoom);
    // 숨긴 객체도 세며 선택 수와는 다른 값이다.
    ui.s.toggle_layer(2, "visible", false).unwrap();
    assert_eq!(read(&ui).1, count);
    ui.tap_raw(-80.0, 0.0);
    assert_eq!((ui.s.hud()["selection"].as_array().unwrap().len(), read(&ui).1), (1, count));
    ui.tool("delete");
    assert_eq!(read(&ui).1, count - 1);
    assert_eq!(read(&Ui::blank()).1, 0);
}

#[test]
fn layers_revision_moves_only_with_layers() {
    let mut ui = Ui::new();
    let start = ui.s.layers_revision();
    ui.tool("line");
    ui.tap(10.0, 10.0).unwrap();
    ui.send_ext("scroll", pointer(0, "mouse", Vec2::new(300.0, 700.0)), 0, 1.0);
    ui.tool("fit");
    ui.s.set_grid_step(5.0).unwrap();
    assert!(ui.s.import_document(b"{").is_err());
    assert_eq!(ui.s.layers_revision(), start);
    ui.s.toggle_layer(2, "visible", false).unwrap();
    ui.s.undo().unwrap();
    ui.s.redo().unwrap();
    assert_eq!(ui.s.layers_revision(), start + 3);
    let document = ui.s.export_document().unwrap();
    ui.s.import_document(&document).unwrap();
    assert_eq!(ui.s.layers_revision(), start + 4, "문서를 바꾸면 내용이 같아도 올린다");
}

fn pdf_options(scope: &str) -> Value {
    json!({"scope": scope, "orientation": "auto", "showFrame": true, "colorMode": "color"})
}

fn export_with(ui: &mut Ui, options: &Value) -> Result<String, ApiError> {
    ui.s.export_pdf_with_options(&options.to_string()).map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[test]
fn pdf_options_choose_scope_and_page() {
    let mut ui = Ui::new();
    let plain = ui.s.export_pdf().unwrap();
    assert_eq!(ui.s.export_pdf_with_options(&pdf_options("all").to_string()).unwrap(), plain);

    // 영역이 없으면 전체 도면으로 대신하지 않는다.
    let missing = export_with(&mut ui, &pdf_options("region")).unwrap_err();
    assert_eq!(
        (missing.field.as_deref(), missing.message.as_str()),
        (Some("region"), "PDF로 내보낼 영역을 먼저 지정하세요")
    );
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    let mut options = pdf_options("region");
    options["showFrame"] = json!(false);
    options["orientation"] = json!("landscape");
    let session = export_with(&mut ui, &options).unwrap();
    assert!(session.contains("/MediaBox [0 0 841.89 595.276]") && session.contains(" re W n\n"));
    assert!(!session.contains("BT /F1 10 Tf"), "표제란이 없다");
    // 명시한 영역이 세션 값보다 우선한다.
    options["region"] = json!({"minX": 0, "minY": 0, "maxX": 30, "maxY": 60});
    options["orientation"] = json!("auto");
    let explicit = export_with(&mut ui, &options).unwrap();
    assert!(explicit.contains("/MediaBox [0 0 595.276 841.89]"));
    options["orientation"] = json!("portrait");
    options["title"] = json!("Detail");
    options["showFrame"] = json!(true);
    let titled = export_with(&mut ui, &options).unwrap();
    assert!(titled.contains("<44657461696C> Tj"));
    assert_region(&ui, REGION);
    // 전체 출력은 영역을 쓰지 않는다.
    let mut all = pdf_options("all");
    all["region"] = json!("무시한다");
    assert_eq!(ui.s.export_pdf_with_options(&all.to_string()).unwrap(), plain);
}

#[test]
fn pdf_options_export_the_current_selection() {
    let mut ui = Ui::new();
    let none = export_with(&mut ui, &pdf_options("selection")).unwrap_err();
    assert_eq!((none.code, none.message.as_str()), (ErrorCode::NotFound, "내보낼 객체를 먼저 선택하세요"));
    ui.tap_raw(-80.0, 0.0);
    let id = ui.s.hud()["selection"][0].as_u64().expect("선택한 객체");
    let mut options = pdf_options("selection");
    options["colorMode"] = json!("monochrome");
    let pdf = export_with(&mut ui, &options).unwrap();
    assert!(pdf.contains("<456E7469746965732031> Tj"), "Entities 1");
    // 숨기거나 지운 객체는 선택에서도 빠진다.
    let layer = ui.s.doc().entity(id).unwrap().layer as i64;
    ui.s.toggle_layer(layer, "visible", false).unwrap();
    assert_eq!(export_with(&mut ui, &options).unwrap_err().code, ErrorCode::NotFound);
    ui.s.toggle_layer(layer, "visible", true).unwrap();
    ui.tap_raw(-80.0, 0.0);
    assert!(export_with(&mut ui, &options).is_ok());
    ui.tool("delete");
    assert_eq!(export_with(&mut ui, &options).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn malformed_pdf_options_are_rejected() {
    let mut ui = Ui::new();
    capture(&mut ui, (-60.0, -40.0), (60.0, 40.0));
    for text in ["", "{", "null", "[]", "{}", r#"["all","auto",true,"color"]"#] {
        assert_eq!(ui.s.export_pdf_with_options(text).unwrap_err().code, ErrorCode::InvalidEvent, "{text}");
    }
    for key in ["scope", "orientation", "showFrame", "colorMode"] {
        for bad in [None, Some(Value::Null), Some(json!("ALL")), Some(json!(1))] {
            let mut options = pdf_options("all");
            match bad {
                Some(v) => options[key] = v,
                None => drop(options.as_object_mut().unwrap().remove(key)),
            }
            assert_eq!(export_with(&mut ui, &options).unwrap_err().code, ErrorCode::InvalidEvent, "{options}");
        }
    }
    let mut titled = pdf_options("all");
    titled["title"] = json!(3);
    assert!(export_with(&mut ui, &titled).is_err());
    // 확정된 세션 영역이 있어도 잘못된 명시값을 대신하지 않는다.
    for region in [
        Value::Null,
        json!([0, 0, 1, 1]),
        json!({"minX": 0, "minY": 0, "maxX": 10}),
        json!({"minX": "0", "minY": 0, "maxX": 10, "maxY": 10}),
        json!({"minX": null, "minY": 0, "maxX": 10, "maxY": 10}),
        json!({"minX": 10, "minY": 0, "maxX": 0, "maxY": 10}),
        json!({"minX": 0, "minY": 0, "maxX": 10, "maxY": 1e-6}),
        json!({"minX": -1.7e308, "minY": 0, "maxX": 1.7e308, "maxY": 10}),
    ] {
        let mut options = pdf_options("region");
        options["region"] = region;
        assert!(export_with(&mut ui, &options).is_err(), "{options}");
    }
    let overflow = r#"{"scope":"region","orientation":"auto","showFrame":true,"colorMode":"color",
        "region":{"minX":0,"minY":0,"maxX":1e999,"maxY":10}}"#;
    assert!(ui.s.export_pdf_with_options(overflow).is_err());
    assert_region(&ui, REGION);
}

#[test]
fn pdf_options_replace_warnings_only_on_success() {
    let mut ui = Ui::blank();
    ui.tool("text");
    ui.tap(0.0, 0.0).unwrap();
    ui.s.submit_text("볼트 \u{E000}", 5.0, 0.0).unwrap();
    export_with(&mut ui, &pdf_options("all")).unwrap();
    assert_eq!(ui.s.warnings().len(), 1);
    assert!(export_with(&mut ui, &pdf_options("region")).is_err());
    assert_eq!(ui.s.warnings().len(), 1);
    let mut empty = pdf_options("region");
    empty["region"] = json!({"minX": 500, "minY": 500, "maxX": 600, "maxY": 600});
    export_with(&mut ui, &empty).unwrap();
    assert!(ui.s.warnings().is_empty());
}

// ── v0.8: 연장·모따기·속성·배열 ─────────────────────────────────

fn act(ui: &mut Ui, request: Value) -> Result<bool, ApiError> {
    let result = ui.s.execute_action(&request.to_string());
    let _ = ui.s.finish(result.as_ref().map(|_| ()).map_err(Clone::clone));
    result
}

fn doc_with(geometry: Vec<Geometry>) -> Ui {
    let mut ed = dodo_core::Editor::default();
    ed.execute(dodo_core::Command::Draw { layer: None, geometry }).unwrap();
    let mut ui = Ui::new();
    ui.s.import_document(&json_io::save(ed.doc()).unwrap()).unwrap();
    ui
}

fn segment(a: (f64, f64), b: (f64, f64)) -> Geometry {
    Geometry::Line { a: Vec2::new(a.0, a.1), b: Vec2::new(b.0, b.1) }
}

/// 일곱 종류를 하나씩. ID는 1부터 순서대로다.
fn every_kind() -> Vec<Geometry> {
    use dodo_core::{DimensionKind, PolyVertex};
    let v = Vec2::new;
    vec![
        segment((10.0, 20.0), (90.0, 20.0)),
        Geometry::Circle { center: v(0.0, 0.0), radius: 5.0 },
        Geometry::Rectangle { center: v(50.0, 60.0), width: 20.0, height: 10.0, rotation: std::f64::consts::FRAC_PI_2 },
        Geometry::Arc { center: v(-40.0, 0.0), radius: 10.0, start: 0.0, sweep: std::f64::consts::PI },
        Geometry::Polyline {
            vertices: vec![PolyVertex::new(0.0, -50.0, 0.0), PolyVertex::new(20.0, -50.0, 1.0)],
            closed: true,
        },
        Geometry::Text { position: v(0.0, 80.0), height: 4.0, rotation: 0.5, content: "첫째\n둘째".into() },
        Geometry::Dimension {
            dimension: DimensionKind::Linear { a: v(0.0, 0.0), b: v(30.0, 40.0), offset: 5.0 },
            text: Some("약 50".into()),
        },
    ]
}

/// 하나만 남기고 고른다. 화면의 탭과 달리 겹친 형상에 영향받지 않는다.
fn only(geometry: Geometry) -> Ui {
    let mut ui = doc_with(vec![geometry]);
    assert_eq!(act(&mut ui, json!({"action": "selectAll"})), Ok(true));
    ui
}

fn summary(ui: &Ui) -> Value {
    ui.s.hud()["selectionSummary"].clone()
}

fn near(v: &Value, expected: f64) {
    assert!((v.as_f64().unwrap_or(f64::NAN) - expected).abs() < 1e-9, "{v} != {expected}");
}

fn edit_overlay(ui: &mut Ui) -> dodo_render::Overlay {
    ui.s.with_frame(|f| match f {
        dodo_render::Frame::Plan(s) => s.overlay.clone(),
        _ => panic!("2D가 아님"),
    })
}

#[test]
fn extend_tool_previews_and_commits() {
    let mut ui = doc_with(vec![segment((0.0, 0.0), (20.0, 0.0)), segment((50.0, -20.0), (50.0, 20.0))]);
    ui.tool("extend");
    let hover = [pointer(1, "mouse", ui.px(19.0, 0.0))];
    let revision = ui.s.hud()["docRevision"].clone();
    ui.send("hover", -1, &hover).unwrap();
    let o = edit_overlay(&mut ui);
    assert_eq!((o.extension, o.markers), (vec![segment((20.0, 0.0), (50.0, 0.0))], vec![Vec2::new(50.0, 0.0)]));
    assert_eq!(ui.s.hud()["docRevision"], revision, "미리보기는 문서를 바꾸지 않는다");
    // 벗어나거나 취소하면 지운다.
    let away = [pointer(1, "mouse", ui.px(20.0, 60.0))];
    ui.send("hover", -1, &away).unwrap();
    assert!(edit_overlay(&mut ui).extension.is_empty());
    let finger = [pointer(0, "finger", ui.px(19.0, 0.0) + Vec2::new(0.0, OFFSET))];
    ui.send("down", 0, &finger).unwrap();
    assert_eq!(edit_overlay(&mut ui).extension.len(), 1, "누르고 있는 동안에도 보인다");
    ui.send("cancel", -1, &finger).unwrap();
    assert!(edit_overlay(&mut ui).extension.is_empty());

    ui.tap(19.0, 0.0).unwrap();
    close(line(ui.s.doc().entity(1).unwrap().geometry.clone()).1, 50.0, 0.0);
    let hud = ui.s.hud();
    assert_eq!(
        (&hud["tool"], &hud["pending"], &hud["haptic"]["kind"]),
        (&json!("extend"), &json!(false), &json!("confirm"))
    );
    assert_eq!(ui.tap(48.0, 0.0).unwrap_err().message, "연장할 방향에 경계가 없습니다");
    ui.s.undo().unwrap();
    close(line(ui.s.doc().entity(1).unwrap().geometry.clone()).1, 20.0, 0.0);
}

#[test]
fn chamfer_tool_keeps_first_pick_on_failure() {
    let circle = Geometry::Circle { center: Vec2::new(0.0, 80.0), radius: 5.0 };
    let mut ui = doc_with(vec![segment((0.0, 0.0), (40.0, 0.0)), segment((0.0, 0.0), (0.0, 40.0)), circle]);
    ui.tool("chamfer");
    assert_eq!(ui.s.hud()["dimension"], json!({"field": "length", "value": "5"}), "기본 거리");
    assert_eq!(ui.tap(5.0, 80.0).unwrap_err().code, ErrorCode::InvalidDimension);
    assert_eq!(ui.s.hud()["pending"], false);
    let negative = ui.submit("length", "-1").unwrap_err();
    assert_eq!(
        (negative.message.as_str(), negative.field.as_deref()),
        ("모따기 거리는 0 이상이어야 합니다", Some("length"))
    );
    ui.submit("length", "60").unwrap();
    ui.tap(30.0, 0.0).unwrap();
    assert_eq!(ui.tap(0.0, 30.0).unwrap_err().message, "선 길이보다 짧은 거리를 입력하세요");
    assert!(ui.tap(30.0, 0.0).is_err(), "같은 선은 거절한다");
    assert_eq!(ui.s.hud()["pending"], true, "첫 선택을 유지한다");
    ui.submit("length", "10").unwrap();
    let hover = [pointer(1, "mouse", ui.px(0.0, 30.0))];
    ui.send("hover", -1, &hover).unwrap();
    let o = edit_overlay(&mut ui);
    assert_eq!(o.markers, [Vec2::new(10.0, 0.0), Vec2::new(0.0, 10.0)]);
    assert_eq!(o.preview.last(), Some(&segment((10.0, 0.0), (0.0, 10.0))));
    ui.tap(0.0, 30.0).unwrap();
    assert_eq!(ui.last(), segment((10.0, 0.0), (0.0, 10.0)));
    assert_eq!(ui.s.hud()["pending"], false);
    ui.s.undo().unwrap();

    // 0은 모따기에서만 받는다.
    ui.tool("chamfer");
    ui.submit("length", "0").unwrap();
    ui.tap(30.0, 0.0).unwrap();
    ui.tool("chamfer");
    assert_eq!(ui.s.hud()["pending"], false, "다시 고르면 진행 중인 선택을 취소한다");
    for (tool, reason) in [
        ("fillet", "반지름은 0보다 커야 합니다"),
        ("offset", "길이는 양수여야 합니다"),
        ("line", "길이는 양수여야 합니다"),
    ] {
        ui.tool(tool);
        assert_eq!(ui.submit("length", "0").unwrap_err().message, reason, "{tool}");
    }
    // 거리를 정하지 않으면 5mm다.
    ui.tool("chamfer");
    ui.tap(30.0, 0.0).unwrap();
    ui.tap(0.0, 30.0).unwrap();
    assert_eq!(ui.last(), segment((5.0, 0.0), (0.0, 5.0)));
}

#[test]
fn select_all_is_not_an_edit() {
    let mut ui = Ui::new();
    let all = ui.count();
    ui.s.toggle_layer(2, "locked", true).unwrap();
    ui.s.toggle_layer(3, "visible", false).unwrap();
    let editable = ui.s.doc().entities().filter(|e| ui.s.doc().is_editable(e)).count();
    assert!(editable > 0 && editable < all);
    ui.tool("line");
    ui.submit("absolute", "0,0").unwrap();
    let revision = ui.s.hud()["docRevision"].clone();
    assert_eq!(act(&mut ui, json!({"action": "selectAll"})), Ok(true));
    let hud = ui.s.hud();
    assert_eq!(hud["selection"].as_array().unwrap().len(), editable);
    assert_eq!((&hud["docRevision"], &hud["pending"], &hud["tool"]), (&revision, &json!(false), &json!("select")));
    assert_eq!(hud["selectionSummary"]["count"], editable);
    assert_eq!(act(&mut ui, json!({"action": "selectAll"})), Ok(false), "이미 모두 골랐다");
    assert_eq!(act(&mut ui, json!({"action": "clearSelection"})), Ok(true));
    assert_eq!(act(&mut ui, json!({"action": "clearSelection"})), Ok(false));
    assert!(summary(&ui).is_null());
    assert_eq!(ui.s.hud()["docRevision"], revision);
    let mut blank = Ui::blank();
    assert_eq!(act(&mut blank, json!({"action": "selectAll"})), Ok(false));
}

#[test]
fn bulk_actions_change_layer_and_construction() {
    let square = |x: f64| Geometry::rect_from_corners(Vec2::new(x, 0.0), Vec2::new(x + 10.0, 10.0));
    let mut ui = doc_with(vec![square(0.0), square(20.0)]);
    let whole = ui.s.export_stl().unwrap().len();
    act(&mut ui, json!({"action": "selectAll"})).unwrap();
    let layer = |id: u64| json!({"action": "setEntityLayer", "layerId": id});
    let aux = |on: bool| json!({"action": "setEntityConstruction", "construction": on});
    assert_eq!(act(&mut ui, layer(2)), Ok(true));
    assert_eq!((&summary(&ui)["layerId"], ui.s.layers()["activeId"].as_u64()), (&json!(2), Some(1)));
    let revision = ui.s.hud()["docRevision"].clone();
    assert_eq!(act(&mut ui, layer(2)), Ok(false));
    assert_eq!(ui.s.hud()["docRevision"], revision);

    // 보조선은 단면에서 빠지고, 되돌리면 다시 들어온다.
    assert_eq!(act(&mut ui, aux(true)), Ok(true));
    assert_eq!(summary(&ui)["construction"], true);
    assert_eq!(ui.s.export_stl().unwrap_err().code, ErrorCode::InvalidProfile);
    assert_eq!(act(&mut ui, aux(true)), Ok(false));
    assert_eq!(act(&mut ui, aux(false)), Ok(true));
    assert_eq!(ui.s.export_stl().unwrap().len(), whole);

    ui.s.toggle_layer(5, "locked", true).unwrap();
    ui.s.toggle_layer(6, "visible", false).unwrap();
    let locked = act(&mut ui, layer(5)).unwrap_err();
    assert_eq!((locked.code, locked.message.as_str()), (ErrorCode::LayerLocked, "잠긴 레이어는 변경할 수 없습니다"));
    for id in [6, 77] {
        let e = act(&mut ui, layer(id)).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (ErrorCode::NotFound, Some("layerId")));
    }
    assert_eq!(summary(&ui)["layerId"], 2);
}

#[test]
fn update_entity_edits_four_kinds_in_place() {
    let v = Vec2::new;
    let kinds = every_kind();
    let update = |mut fields: Value| {
        fields["action"] = json!("updateEntity");
        fields["id"] = json!(1);
        fields
    };
    let mut ui = only(kinds[0].clone());
    assert_eq!(act(&mut ui, update(json!({"kind": "line", "lengthMm": 40, "angleDeg": 90}))), Ok(true));
    let (a, b) = line(ui.last());
    assert_eq!(a, v(10.0, 20.0));
    close(b, 10.0, 60.0);
    let mut ui = only(kinds[1].clone());
    assert_eq!(act(&mut ui, update(json!({"kind": "circle", "radiusMm": 7.5}))), Ok(true));
    assert_eq!(ui.last(), Geometry::Circle { center: v(0.0, 0.0), radius: 7.5 });
    let mut ui = only(kinds[2].clone());
    let request = update(json!({"kind": "rectangle", "widthMm": 30, "heightMm": 12, "rotationDeg": 180}));
    assert_eq!(act(&mut ui, request), Ok(true));
    let expected =
        Geometry::Rectangle { center: v(50.0, 60.0), width: 30.0, height: 12.0, rotation: std::f64::consts::PI };
    assert_eq!(ui.last(), expected);
    let mut ui = only(kinds[5].clone());
    let request = update(json!({"kind": "text", "content": "가\r\n\"나\"", "heightMm": 6, "rotationDeg": 0}));
    assert_eq!(act(&mut ui, request), Ok(true));
    let expected =
        Geometry::Text { position: v(0.0, 80.0), height: 6.0, rotation: 0.0, content: "가\n\"나\"".into() };
    assert_eq!(ui.last(), expected);
    assert_eq!(summary(&ui)["count"], 1, "선택을 유지한다");
    ui.s.undo().unwrap();
    assert_eq!(ui.last(), kinds[5]);
}

/// HUD로 받은 값을 그대로 돌려보내면 단위 변환 오차로도 도면이 바뀌지 않는다.
#[test]
fn unchanged_values_leave_no_history() {
    let tilted = segment((0.1, 0.2), (3.7, -9.3));
    let keys = [("line", 2), ("circle", 1), ("rectangle", 3), ("text", 3), ("arc", 3), ("polyline", 1)];
    let turned = Geometry::Arc { center: Vec2::new(1.0, 2.0), radius: 3.3, start: -7.1, sweep: 1.234_567_890_123 };
    for g in every_kind().into_iter().chain([tilted, turned]) {
        let mut ui = only(g.clone());
        let mut entity = summary(&ui)["entity"].clone();
        let Some((_, fields)) = keys.iter().find(|(k, _)| entity["kind"] == *k) else { continue };
        let map = entity.as_object_mut().unwrap();
        map.retain(|k, _| {
            !["areaMm2", "circumferenceMm", "arcLengthMm", "vertexCount", "canClose"].contains(&k.as_str())
        });
        if map["kind"] == "polyline" {
            map.remove("lengthMm");
        }
        map.insert("action".into(), json!("updateEntity"));
        assert_eq!(map.len(), fields + 3);
        let revision = ui.s.hud()["docRevision"].clone();
        assert_eq!(act(&mut ui, entity), Ok(false), "{g:?}");
        assert_eq!((ui.last(), &ui.s.hud()["docRevision"]), (g, &revision));
    }
}

#[test]
fn array_actions_copy_the_selection() {
    let mut ui = only(Geometry::Circle { center: Vec2::new(30.0, 0.0), radius: 2.0 });
    let rect =
        |rows: u64, cols: u64| json!({"action": "rectangularArray", "rows": rows, "cols": cols, "dx": 20, "dy": -20});
    let polar = |count: u64, degrees: f64| json!({"action": "polarArray", "cx": 0, "cy": 0, "count": count, "angleDeg": degrees, "rotateItems": true});
    let center = |ui: &Ui| circle(ui).0;
    assert_eq!(act(&mut ui, rect(2, 3)), Ok(true));
    assert_eq!((ui.count(), &ui.s.hud()["selection"]), (6, &json!([1])));
    close(center(&ui), 70.0, -20.0);
    ui.s.undo().unwrap();
    assert_eq!(act(&mut ui, polar(6, 360.0)), Ok(true));
    assert_eq!(ui.count(), 6);
    ui.s.undo().unwrap();
    assert_eq!(act(&mut ui, polar(3, -180.0)), Ok(true));
    close(center(&ui), -30.0, 0.0);
    ui.s.undo().unwrap();
    assert_eq!(ui.count(), 1);

    let limit = "사본은 최대 500개까지 만들 수 있습니다. 개수를 줄이세요.";
    for over in [rect(1, 502), rect(u64::MAX, u64::MAX), polar(502, 360.0), polar(u64::MAX, 360.0)] {
        let e = act(&mut ui, over).unwrap_err();
        assert_eq!((e.code, e.message.as_str()), (ErrorCode::InvalidDimension, limit));
    }
    assert_eq!(act(&mut ui, rect(1, 1)).unwrap_err().code, ErrorCode::InvalidDimension);
    let overlap = json!({"action": "polarArray", "cx": 30, "cy": 0, "count": 4, "angleDeg": 360, "rotateItems": false});
    assert!(act(&mut ui, overlap).unwrap_err().message.contains("중심"));
    assert_eq!(act(&mut ui, rect(1, 501)), Ok(true));
    assert_eq!(ui.count(), 501);
}

/// 잘못된 요청은 문서·선택·이력을 바꾸기 전에 한국어 오류로 막는다.
#[test]
fn malformed_actions_are_rejected() {
    use ErrorCode::{InvalidDimension, InvalidEvent, NotFound};
    let mut ui = only(segment((0.0, 0.0), (10.0, 0.0)));
    let rect = r#"{"action":"rectangularArray","rows":2,"cols":3,"dx":20,"dy":20}"#;
    let polar = r#"{"action":"polarArray","cx":0,"cy":0,"count":6,"angleDeg":360,"rotateItems":true}"#;
    let update = r#"{"action":"updateEntity","id":1,"kind":"line","lengthMm":80,"angleDeg":30}"#;
    let swap = |text: &str, from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    };
    let cases = [
        ("{".to_string(), InvalidEvent, None),
        ("[]".into(), InvalidEvent, None),
        ("null".into(), InvalidEvent, None),
        ("{}".into(), InvalidEvent, Some("action")),
        (r#"{"action":7}"#.into(), InvalidEvent, Some("action")),
        (r#"{"action":"burst"}"#.into(), InvalidEvent, Some("action")),
        (r#"{"action":"explode"}"#.into(), InvalidDimension, None),
        (r#"{"action":"join"}"#.into(), InvalidDimension, None),
        (r#"{"action":"selectAll","extra":1}"#.into(), InvalidEvent, Some("extra")),
        (r#"{"action":"setEntityLayer"}"#.into(), InvalidEvent, Some("layerId")),
        (r#"{"action":"setEntityLayer","layerId":"2"}"#.into(), InvalidEvent, Some("layerId")),
        (r#"{"action":"setEntityLayer","layerId":-2}"#.into(), InvalidDimension, Some("layerId")),
        (r#"{"action":"setEntityLayer","layerId":1e30}"#.into(), InvalidDimension, Some("layerId")),
        (r#"{"action":"setEntityConstruction","construction":1}"#.into(), InvalidEvent, Some("construction")),
        (r#"{"action":"setEntityConstruction","construction":null}"#.into(), InvalidEvent, Some("construction")),
        (swap(rect, "\"rows\":2", "\"rows\":0"), InvalidDimension, Some("rows")),
        (swap(rect, "\"rows\":2", "\"rows\":2.5"), InvalidDimension, Some("rows")),
        (swap(rect, "\"rows\":2", "\"rows\":-2"), InvalidDimension, Some("rows")),
        (swap(rect, "\"rows\":2", "\"rows\":99999999999999999999"), InvalidDimension, Some("rows")),
        (swap(rect, "\"cols\":3", "\"cols\":\"3\""), InvalidEvent, Some("cols")),
        (swap(rect, "\"dx\":20", "\"dx\":0"), InvalidDimension, Some("dx")),
        (swap(rect, "\"dy\":20", "\"dy\":0"), InvalidDimension, Some("dy")),
        (swap(rect, "\"dx\":20", "\"dx\":1e999"), InvalidEvent, None),
        (swap(rect, "\"dx\":20", "\"dx\":NaN"), InvalidEvent, None),
        (swap(rect, ",\"dy\":20", ""), InvalidEvent, Some("dy")),
        (swap(polar, "\"count\":6", "\"count\":1"), InvalidDimension, Some("count")),
        (swap(polar, "\"count\":6", "\"count\":6.0"), InvalidDimension, Some("count")),
        (swap(polar, "360", "0"), InvalidDimension, Some("angleDeg")),
        (swap(polar, "360", "360.5"), InvalidDimension, Some("angleDeg")),
        (swap(polar, "true", "\"true\""), InvalidEvent, Some("rotateItems")),
        (swap(polar, "rotateItems", "rotate_items"), InvalidEvent, Some("rotateItems")),
        (swap(update, "\"id\":1", "\"id\":2"), NotFound, None),
        (swap(update, "\"id\":1", "\"id\":1.5"), InvalidEvent, Some("id")),
        (swap(update, "\"line\"", "\"spline\""), InvalidEvent, Some("kind")),
        (swap(update, "\"line\"", "\"dimension\""), InvalidEvent, Some("kind")),
        (swap(update, "\"line\"", "\"arc\""), InvalidEvent, Some("radiusMm")),
        (
            swap(update, "\"line\",\"lengthMm\":80,\"angleDeg\":30", "\"circle\",\"radiusMm\":3"),
            InvalidEvent,
            Some("kind"),
        ),
        (swap(update, "80", "0"), InvalidDimension, Some("lengthMm")),
        (swap(update, "80", "-1"), InvalidDimension, Some("lengthMm")),
        (swap(update, "80", "1e300"), InvalidDimension, None),
        (swap(update, "80", "\"80\""), InvalidEvent, Some("lengthMm")),
        (swap(update, ",\"angleDeg\":30", ""), InvalidEvent, Some("angleDeg")),
    ];
    // 되돌린 이력이 남아 있어야 redo 보존까지 확인된다.
    act(&mut ui, json!({"action": "setEntityConstruction", "construction": true})).unwrap();
    ui.s.undo().unwrap();
    let before = ui.document_state();
    for (text, code, field) in cases {
        let e = ui.s.execute_action(&text).expect_err(&text);
        assert_eq!((e.code, e.field.as_deref()), (code, field), "{text}: {e:?}");
        assert!(e.message.chars().any(|c| ('가'..='힣').contains(&c)), "{text}: {}", e.message);
        assert_eq!(ui.document_state(), before, "{text}");
    }
    let rows = ui.s.execute_action(&swap(rect, "\"rows\":2", "\"rows\":0")).unwrap_err();
    assert_eq!(rows.message, "행 수는 1 이상의 정수로 입력하세요");
    assert_eq!(ui.s.execute_action("{").unwrap_err().message, "요청 형식을 확인하세요");
    assert_eq!(ui.s.hud()["canRedo"], true);

    act(&mut ui, json!({"action": "clearSelection"})).unwrap();
    for text in [
        rect,
        polar,
        update,
        r#"{"action":"setEntityLayer","layerId":2}"#,
        r#"{"action":"setEntityConstruction","construction":true}"#,
    ] {
        let e = ui.s.execute_action(text).unwrap_err();
        assert_eq!((e.code, e.message.as_str()), (NotFound, "선택한 객체를 찾을 수 없습니다"), "{text}");
    }
    let mut text = only(every_kind().swap_remove(5));
    let blank =
        json!({"action": "updateEntity", "id": 1, "kind": "text", "content": " \n", "heightMm": 4, "rotationDeg": 0});
    assert_eq!(act(&mut text, blank).unwrap_err().field.as_deref(), Some("content"));
}

#[test]
fn summary_describes_each_kind() {
    use std::f64::consts::PI;
    let expected: [(&str, &[(&str, f64)]); 7] = [
        ("line", &[("lengthMm", 80.0), ("angleDeg", 0.0)]),
        ("circle", &[("radiusMm", 5.0), ("circumferenceMm", 10.0 * PI), ("areaMm2", 25.0 * PI)]),
        ("rectangle", &[("widthMm", 20.0), ("heightMm", 10.0), ("rotationDeg", 90.0), ("areaMm2", 200.0)]),
        ("arc", &[("radiusMm", 10.0), ("startDeg", 0.0), ("sweepDeg", 180.0), ("arcLengthMm", 10.0 * PI)]),
        ("polyline", &[("vertexCount", 2.0), ("lengthMm", 20.0 + 10.0 * PI), ("areaMm2", 50.0 * PI)]),
        ("text", &[("heightMm", 4.0), ("rotationDeg", 0.5f64.to_degrees())]),
        ("dimension", &[]),
    ];
    for (g, (kind, fields)) in every_kind().into_iter().zip(expected) {
        let s = summary(&only(g));
        assert_eq!((&s["count"], &s["counts"]), (&json!(1), &json!({kind: 1})));
        assert_eq!((&s["layerId"], &s["construction"]), (&json!(1), &json!(false)));
        assert_eq!((&s["entity"]["id"], &s["entity"]["kind"]), (&json!(1), &json!(kind)));
        for (key, value) in fields {
            near(&s["entity"][key], *value);
        }
    }
    // 90° 돌린 사각형의 경계는 월드 축 기준이다.
    let rect = summary(&only(every_kind().swap_remove(2)))["bounds"].clone();
    near(&rect["widthMm"], 10.0);
    near(&rect["heightMm"], 20.0);
    near(&rect["minX"], 45.0);
    let polyline = summary(&only(every_kind().swap_remove(4)));
    assert_eq!((&polyline["entity"]["closed"], &polyline["entity"]["vertexCount"]), (&json!(true), &json!(2)));
    let open = Geometry::Polyline {
        vertices: vec![dodo_core::PolyVertex::new(0.0, 0.0, 0.0), dodo_core::PolyVertex::new(9.0, 0.0, 0.0)],
        closed: false,
    };
    let open = summary(&only(open))["entity"].clone();
    assert!(open["closed"] == false && open.as_object().unwrap().contains_key("areaMm2") && open["areaMm2"].is_null());
    assert_eq!(summary(&only(every_kind().swap_remove(5)))["entity"]["content"], "첫째\n둘째");
    let dimension = summary(&only(every_kind().swap_remove(6)))["entity"].clone();
    assert_eq!((&dimension["dimensionKind"], &dimension["displayValue"]), (&json!("linear"), &json!("약 50")));
}

#[test]
fn summary_merges_selection_and_follows_edits() {
    let mut ui = Ui::new();
    assert!(summary(&ui).is_null() && ui.s.hud().get("selectionSummary").is_some());
    act(&mut ui, json!({"action": "selectAll"})).unwrap();
    let s = summary(&ui);
    let total: u64 = s["counts"].as_object().unwrap().values().map(|n| n.as_u64().unwrap()).sum();
    assert_eq!((s["count"].as_u64(), s["counts"]["circle"].as_u64()), (Some(total), Some(8)));
    assert!(s["layerId"].is_null() && s["construction"].is_null() && s["entity"].is_null());

    // 레이어와 보조선은 따로 판단한다.
    act(&mut ui, json!({"action": "setEntityLayer", "layerId": 2})).unwrap();
    assert_eq!((&summary(&ui)["layerId"], &summary(&ui)["construction"]), (&json!(2), &Value::Null));
    act(&mut ui, json!({"action": "setEntityConstruction", "construction": false})).unwrap();
    assert_eq!(summary(&ui)["construction"], false);
    ui.s.undo().unwrap();
    assert!(summary(&ui)["construction"].is_null(), "되돌린 상태를 따른다");
    ui.s.undo().unwrap();
    assert!(summary(&ui)["layerId"].is_null());

    // 포인터와 시점은 요약을 바꾸지 않는다.
    let before = summary(&ui);
    let hover = [pointer(1, "mouse", Vec2::new(300.0, 300.0))];
    ui.send("hover", -1, &hover).unwrap();
    ui.send_ext("scroll", pointer(0, "mouse", Vec2::new(300.0, 300.0)), 0, 2.0);
    assert_eq!(summary(&ui), before);
    // 다른 문서를 열면 이력 위치가 같아도 이전 요약을 쓰지 않는다.
    ui.s.import_document(&json_io::save(&sample::bracket()).unwrap()).unwrap();
    assert!(summary(&ui).is_null());
}

/// 모깎기와 모따기는 같은 순서로 동작한다. 실패해도 첫 변과 수치를 잃지 않고 미리보기는 결과와 같다.
#[test]
fn corner_tools_preview_retry_and_commit() {
    let (a, b) = (segment((0.0, 0.0), (40.0, 0.0)), segment((0.0, 0.0), (0.0, 20.0)));
    let rect = Geometry::rect_from_corners(Vec2::ZERO, Vec2::new(40.0, 20.0));
    for tool in ["chamfer", "fillet"] {
        for shapes in [vec![a.clone(), b.clone()], vec![rect.clone()]] {
            let mut ui = doc_with(shapes.clone());
            ui.tool(tool);
            assert_eq!(ui.s.hud()["dimension"], json!({"field": "length", "value": "5"}), "{tool} 기본값");
            assert!(ui.tap(100.0, 100.0).is_err());
            assert!(ui.s.hud()["pending"] == false && edit_overlay(&mut ui).picked.is_none());
            ui.tap(30.0, 0.0).unwrap();
            let o = edit_overlay(&mut ui);
            let (edge, at) = o.picked.expect("손을 떼도 첫 선택이 보인다");
            assert!(edge.length() == 40.0 && at.distance(Vec2::new(30.0, 0.0)) < 1e-6);
            assert!(o.preview.is_empty() && o.markers.is_empty());

            // 둘째 입력이 빗나가거나 너무 커도 첫 선택과 수치를 지킨다.
            ui.submit("length", "25").unwrap();
            let haptic = ui.s.hud()["haptic"].clone();
            let error = ui.s.hud()["lastError"].clone();
            let (revision, hover) = (ui.s.hud()["docRevision"].clone(), ui.px(0.0, 12.0));
            ui.send("hover", -1, &[pointer(1, "mouse", hover)]).unwrap();
            let o = edit_overlay(&mut ui);
            assert!(o.picked.is_some() && o.preview.is_empty() && o.markers.is_empty(), "과한 수치");
            assert_eq!((&ui.s.hud()["haptic"], &ui.s.hud()["lastError"]), (&haptic, &error), "호버는 알리지 않는다");
            let reason = if tool == "chamfer" {
                "선 길이보다 짧은 거리를 입력하세요"
            } else {
                "반지름을 줄이세요"
            };
            assert_eq!(ui.tap(0.0, 12.0).unwrap_err().message, reason);
            assert!(ui.tap(100.0, 100.0).is_err());
            assert!(ui.tap(20.0, 0.0).is_err(), "같은 변");
            assert!(ui.submit("length", "-3").is_err());
            let hud = ui.s.hud();
            assert_eq!((&hud["pending"], &hud["dimension"]["value"]), (&json!(true), &json!("25")));

            // 같은 후보를 가리킨 채 수치를 고치면 바로 다시 그린다.
            ui.send("hover", -1, &[pointer(1, "mouse", hover)]).unwrap();
            assert!(edit_overlay(&mut ui).preview.is_empty());
            ui.submit("length", "4").unwrap();
            let o = edit_overlay(&mut ui);
            let link = o.preview.clone();
            assert!(link.len() == 1 && o.markers.len() == 2 && o.preview_on_original && o.extension.is_empty());
            for (x, y) in [(4.0, 0.0), (0.0, 4.0)] {
                assert!(o.markers.iter().any(|m| m.distance(Vec2::new(x, y)) < 1e-9), "{tool} {:?}", o.markers);
            }
            // 벗어나면 그 프레임에서 지운다.
            for action in ["hover", "cancel"] {
                let away = ui.px(100.0, 100.0);
                ui.send(action, -1, &[pointer(1, "mouse", away)]).unwrap();
                let o = edit_overlay(&mut ui);
                assert!(o.picked.is_some() && o.preview.is_empty() && o.markers.is_empty());
            }
            assert_eq!(ui.s.hud()["docRevision"], revision, "확정 전에는 문서가 그대로다");

            ui.tap(0.0, 12.0).unwrap();
            let hud = ui.s.hud();
            assert_eq!((&hud["pending"], &hud["haptic"]["kind"]), (&json!(false), &json!("confirm")));
            // 외곽선은 마지막 변과 첫 변이 만나는 모서리라 새 변이 맨 앞이다.
            let made = ui.last().segments()[0];
            let link = link[0].segments()[0];
            for t in [0.0, 0.5, 1.0] {
                assert!(link.distance(made.point_at(t)) < 1e-9 && made.distance(link.point_at(t)) < 1e-9, "{tool} {t}");
            }
            let o = edit_overlay(&mut ui);
            assert!(o.picked.is_none() && o.preview.is_empty());
            ui.s.undo().unwrap();
            let restored: Vec<_> = ui.s.doc().entities().map(|e| e.geometry.clone()).collect();
            assert_eq!(restored, shapes, "한 번에 원래 종류와 형상으로 돌아간다");
        }
    }
}

/// 쓸 수 없는 변은 첫 선택으로 받지 않는다.
#[test]
fn corner_tools_refuse_curves_and_locked_edges() {
    for tool in ["chamfer", "fillet"] {
        let mut ui = doc_with(every_kind());
        ui.tool(tool);
        // 원, 호, 닫힌 폴리선의 곡선 변, 문자, 치수.
        for (x, y) in [(5.0, 0.0), (-40.0, 10.0), (10.0, -40.0), (0.0, 80.0), (18.5, 33.0)] {
            assert!(ui.tap(x, y).is_err(), "{tool} ({x}, {y})");
            assert_eq!(ui.s.hud()["pending"], false, "{tool} ({x}, {y})");
        }
        ui.tap(10.0, -50.0).unwrap();
        assert_eq!(ui.s.hud()["pending"], true, "같은 폴리선의 직선 변은 받는다");
        // 도구를 바꾸면 표식까지 지운다.
        ui.tool("line");
        assert!(edit_overlay(&mut ui).picked.is_none() && ui.s.hud()["pending"] == false);
        let active = ui.s.doc().active_layer().unwrap() as i64;
        ui.s.toggle_layer(active, "locked", true).unwrap();
        ui.tool(tool);
        assert!(ui.tap(80.0, 20.0).is_err());
        assert_eq!(ui.s.hud()["pending"], false);
    }
}

/// 거리 0은 교점 표식 하나만 보이고, 이미 만난 모서리는 이력을 남기지 않는다.
#[test]
fn zero_chamfer_shows_one_point() {
    let mut ui = doc_with(vec![Geometry::rect_from_corners(Vec2::ZERO, Vec2::new(40.0, 20.0))]);
    ui.tool("chamfer");
    ui.submit("length", "0").unwrap();
    ui.tap(30.0, 0.0).unwrap();
    let hover = [pointer(1, "mouse", ui.px(0.0, 12.0))];
    ui.send("hover", -1, &hover).unwrap();
    let o = edit_overlay(&mut ui);
    assert!(o.preview.is_empty());
    assert_eq!(o.markers, [Vec2::ZERO]);
    let revision = ui.s.hud()["docRevision"].clone();
    ui.tap(0.0, 12.0).unwrap();
    assert_eq!((&ui.s.hud()["docRevision"], ui.s.hud()["pending"].as_bool()), (&revision, Some(false)));
}

// ── v0.10: 분해·결합·원호·레이어 편집과 3D 보기 ───────────────────

fn select_all(ui: &mut Ui) {
    act(ui, json!({"action": "selectAll"})).unwrap();
}

fn selected(ui: &Ui) -> Vec<u64> {
    serde_json::from_value(ui.s.hud()["selection"].clone()).unwrap()
}

/// 가능하다고 보인 명령은 성공하고, 결과 선택과 되돌린 선택이 HUD에 그대로 나온다.
#[test]
fn join_and_explode_follow_the_summary() {
    let corner = |a, b| segment(a, b);
    let mut ui = doc_with(vec![
        corner((0.0, 0.0), (30.0, 0.0)),
        corner((30.0, 20.0), (30.0, 0.0)),
        Geometry::Arc { center: Vec2::new(15.0, 20.0), radius: 15.0, start: 0.0, sweep: std::f64::consts::PI },
        corner((0.0, 20.0), (0.0, 0.0)),
    ]);
    let (join, explode) = (json!({"action": "join"}), json!({"action": "explode"}));
    select_all(&mut ui);
    let s = summary(&ui);
    assert_eq!((&s["canJoin"], &s["canExplode"]), (&json!(true), &json!(false)));
    assert_eq!(act(&mut ui, join.clone()), Ok(true));
    assert_eq!((ui.count(), selected(&ui)), (1, vec![5]));
    assert_eq!(ui.s.hud()["haptic"]["kind"], "confirm");
    let s = summary(&ui);
    assert_eq!((&s["canJoin"], &s["canExplode"]), (&json!(false), &json!(true)));
    assert_eq!(s["explodeCount"], 1);
    assert_eq!((&s["entity"]["closed"], &s["entity"]["canClose"]), (&json!(true), &json!(true)));
    let e = act(&mut ui, join.clone()).unwrap_err();
    assert_eq!((e.code, e.message.as_str()), (ErrorCode::InvalidDimension, "끝점이 맞닿은 두 객체 이상을 선택하세요"));
    assert_eq!(act(&mut ui, explode.clone()), Ok(true));
    assert_eq!(selected(&ui), [6, 7, 8, 9]);
    let undo = |ui: &mut Ui| {
        let r = ui.s.undo();
        ui.s.finish(r).unwrap();
    };
    undo(&mut ui);
    assert_eq!(selected(&ui), [5]);
    undo(&mut ui);
    assert_eq!((selected(&ui), &summary(&ui)["canJoin"]), (vec![1, 2, 3, 4], &json!(true)));
    ui.s.redo().unwrap();
    assert_eq!(selected(&ui), [5]);

    // 3D에서는 형상을 바꾸지 않는다.
    ui.s.set_view_mode("3d").unwrap();
    let before = ui.document_state();
    let close = json!({"action": "updateEntity", "id": 5, "kind": "polyline", "closed": false});
    for request in [join.clone(), explode.clone(), close] {
        assert_eq!(act(&mut ui, request).unwrap_err().code, ErrorCode::InvalidEvent);
        assert_eq!(ui.document_state(), before);
    }
    ui.s.set_view_mode("2d").unwrap();
    act(&mut ui, json!({"action": "clearSelection"})).unwrap();
    for request in [join, explode] {
        assert_eq!(act(&mut ui, request).unwrap_err().code, ErrorCode::NotFound);
    }
}

#[test]
fn arcs_are_edited_about_their_center() {
    let center = Vec2::new(-40.0, 3.0);
    let mut ui = only(Geometry::Arc { center, radius: 10.0, start: 0.3, sweep: 1.0 });
    let update = |r: f64, start: f64, sweep: f64| json!({"action": "updateEntity", "id": 1, "kind": "arc", "radiusMm": r, "startDeg": start, "sweepDeg": sweep});
    assert_eq!(act(&mut ui, update(12.5, 25.0, -90.0)), Ok(true));
    let e = summary(&ui)["entity"].clone();
    for (key, value) in
        [("radiusMm", 12.5), ("startDeg", 295.0), ("sweepDeg", 90.0), ("arcLengthMm", 19.634954084936208)]
    {
        near(&e[key], value);
    }
    let Geometry::Arc { center: c, start, sweep, .. } = ui.last() else { panic!() };
    assert!(c == center && sweep > 0.0);
    close(
        c + 12.5 * dodo_core::geom::unit(start + sweep),
        -40.0 + 12.5 * 25f64.to_radians().cos(),
        3.0 + 12.5 * 25f64.to_radians().sin(),
    );
    // 같은 궤적을 다르게 적어도 바뀐 것이 없다.
    for same in [update(12.5, 295.0, 90.0), update(12.5, -65.0, 90.0), update(12.5, 655.0, 90.0)] {
        assert_eq!(act(&mut ui, same.clone()), Ok(false), "{same}");
    }
    let before = ui.document_state();
    for (request, field) in [
        (update(12.5, 0.0, 0.0), "sweepDeg"),
        (update(12.5, 0.0, 360.0), "sweepDeg"),
        (update(12.5, 0.0, -360.0), "sweepDeg"),
        (update(12.5, 0.0, 1e-12), "sweepDeg"),
        (update(0.0, 0.0, 90.0), "radiusMm"),
        (update(-1.0, 0.0, 90.0), "radiusMm"),
        (update(1e-9, 0.0, 90.0), "radiusMm"),
        (update(1e300, 0.0, 90.0), "radiusMm"),
    ] {
        let e = act(&mut ui, request.clone()).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (ErrorCode::InvalidDimension, Some(field)), "{request}");
        assert_eq!(ui.document_state(), before);
    }
    assert_eq!(act(&mut ui, update(12.5, 0.0, 359.9)), Ok(true));
    // 반지름만 고치면 각도의 라디안은 그대로다.
    let mut ui = only(Geometry::Arc { center, radius: 10.0, start: -7.1, sweep: 1.1 });
    let e = summary(&ui)["entity"].clone();
    act(&mut ui, update(20.0, e["startDeg"].as_f64().unwrap(), e["sweepDeg"].as_f64().unwrap())).unwrap();
    assert_eq!(ui.last(), Geometry::Arc { center, radius: 20.0, start: -7.1, sweep: 1.1 });
}

#[test]
fn polylines_open_and_close_without_losing_bulges() {
    use dodo_core::PolyVertex;
    let set = |closed: bool| json!({"action": "updateEntity", "id": 1, "kind": "polyline", "closed": closed});
    let poly = |bulges: &[f64], closed| Geometry::Polyline {
        vertices: bulges
            .iter()
            .enumerate()
            .map(|(i, &b)| PolyVertex::new(i as f64 * 10.0, (i % 2) as f64 * 8.0, b))
            .collect(),
        closed,
    };
    // 닫기 구간이 호인 윤곽은 열었다가 닫아도 원래 호가 살아난다.
    let original = poly(&[0.0, 0.3, -0.7], true);
    let mut ui = only(original.clone());
    assert_eq!(act(&mut ui, set(false)), Ok(true));
    let s = summary(&ui)["entity"].clone();
    assert!(s["areaMm2"].is_null() && s["canClose"] == true);
    assert_eq!(act(&mut ui, set(false)), Ok(false));
    assert_eq!(act(&mut ui, set(true)), Ok(true));
    assert_eq!(ui.last(), original);

    let mut line = only(poly(&[0.0, 0.0], false));
    assert_eq!(summary(&line)["entity"]["canClose"], false);
    let e = act(&mut line, set(true)).unwrap_err();
    assert_eq!((e.code, e.field.as_deref()), (ErrorCode::InvalidDimension, Some("closed")));
    assert_eq!(e.message, "직선만 있으면 정점이 3개 이상 필요합니다");
    let mut curved = only(poly(&[0.5, 0.0], false));
    assert_eq!(act(&mut curved, set(true)), Ok(true));
    let request = json!({"action": "updateEntity", "id": 1, "kind": "polyline", "closed": 1});
    assert_eq!(act(&mut curved, request).unwrap_err().code, ErrorCode::InvalidEvent);
}

#[test]
fn layers_are_edited_in_both_modes() {
    let mut ui = Ui::new();
    let counts = |ui: &Ui| -> Vec<u64> {
        ui.s.layers()["layers"].as_array().unwrap().iter().map(|l| l["entityCount"].as_u64().unwrap()).collect()
    };
    assert_eq!(counts(&ui).iter().sum::<u64>(), ui.count() as u64);
    let update = json!({"action": "updateLayer", "layerId": 2, "name": " 가공선 ", "colorHex": "#71ceff", "lineType": "hidden", "extrudable": false});
    let active = ui.s.layers()["activeId"].clone();
    assert_eq!(act(&mut ui, update.clone()), Ok(true));
    let layer = ui.s.layers()["layers"][1].clone();
    assert_eq!(
        layer,
        json!({"id": 2, "name": "가공선", "color": "#71CEFF", "visible": true, "locked": false,
            "lineType": "hidden", "extrudable": false, "entityCount": counts(&ui)[1]})
    );
    assert_eq!(ui.s.layers()["activeId"], active);
    let revision = (ui.s.hud()["docRevision"].clone(), ui.s.hud()["haptic"].clone(), ui.s.layers_revision());
    assert_eq!(act(&mut ui, update.clone()), Ok(false));
    assert_eq!((ui.s.hud()["docRevision"].clone(), ui.s.hud()["haptic"].clone(), ui.s.layers_revision()), revision);

    let with = |key: &str, value: Value| {
        let mut u = update.clone();
        u[key] = value;
        u
    };
    let mut extra = update.clone();
    extra["visible"] = json!(true);
    let mut missing = update.clone();
    missing.as_object_mut().unwrap().remove("extrudable");
    use ErrorCode::{InvalidDimension, InvalidEvent, NotFound};
    let cases = [
        (with("name", json!("외곽")), InvalidDimension, "name"),
        (with("name", json!(" ")), InvalidDimension, "name"),
        (with("name", json!(3)), InvalidEvent, "name"),
        (with("colorHex", json!("71CEFF")), InvalidDimension, "colorHex"),
        (with("lineType", json!("dashed")), InvalidEvent, "lineType"),
        (with("extrudable", json!("no")), InvalidEvent, "extrudable"),
        (with("layerId", json!(99)), NotFound, "layerId"),
        (with("layerId", json!("2")), InvalidEvent, "layerId"),
        (extra, InvalidEvent, "visible"),
        (missing, InvalidEvent, "extrudable"),
    ];
    for (request, code, field) in cases {
        let e = act(&mut ui, request.clone()).unwrap_err();
        assert_eq!((e.code, e.field.as_deref()), (code, Some(field)), "{request}");
        assert_eq!(ui.s.layers()["layers"][1], layer);
    }

    // 3D에서도 바꿀 수 있고, 잠긴 레이어의 속성도 고친다. 돌출에서 빼면 모델이 따라온다.
    ui.s.undo().unwrap();
    ui.s.set_view_mode("3d").unwrap();
    let volume = |ui: &Ui| ui.s.hud()["solidSummary"]["volumeMm3"].as_f64();
    let whole = volume(&ui).unwrap();
    ui.s.toggle_layer(2, "locked", true).unwrap();
    assert_eq!(act(&mut ui, update), Ok(true));
    assert!(volume(&ui).unwrap() > whole, "구멍이 단면에서 빠진다");
}

#[test]
fn grid_visibility_is_a_view_setting() {
    let mut ui = Ui::new();
    let shown = |ui: &mut Ui| {
        ui.s.with_frame(|f| match f {
            dodo_render::Frame::Plan(s) => s.show_grid,
            dodo_render::Frame::Solid(s) => s.show_grid,
            dodo_render::Frame::Empty => panic!("빈 화면"),
        })
    };
    let set = |visible: bool| json!({"action": "setGridVisible", "visible": visible});
    assert!(shown(&mut ui) && ui.s.hud()["showGrid"] == true);
    let (state, step) = (ui.document_state(), ui.s.hud()["gridStepMm"].clone());
    assert_eq!(act(&mut ui, set(false)), Ok(true));
    assert_eq!(act(&mut ui, set(false)), Ok(false));
    assert!(!shown(&mut ui) && ui.s.hud()["showGrid"] == false);
    assert_eq!((ui.document_state(), &ui.s.hud()["gridStepMm"]), (state, &step));
    ui.s.set_view_mode("3d").unwrap();
    assert!(!shown(&mut ui), "두 모드가 함께 쓴다");
    assert_eq!(act(&mut ui, set(true)), Ok(true));
    assert!(shown(&mut ui));
    act(&mut ui, set(false)).unwrap();
    let document = ui.s.export_document().unwrap();
    ui.s.import_document(&document).unwrap();
    assert!(!shown(&mut ui), "도면을 바꿔도 유지한다");
    for bad in [json!({"action": "setGridVisible"}), json!({"action": "setGridVisible", "visible": 0})] {
        assert_eq!(act(&mut ui, bad).unwrap_err().code, ErrorCode::InvalidEvent);
    }
}

#[test]
fn preset_survives_pinch_until_twist() {
    let mut ui = Ui::new();
    ui.s.set_view_mode("3d").unwrap();
    act(&mut ui, json!({"action": "setView3D", "preset": "top"})).unwrap();
    let a = pointer(0, "finger", Vec2::new(200.0, 400.0));
    let pair = |y| [a.clone(), pointer(1, "finger", Vec2::new(600.0, y))];
    ui.send("down", 0, std::slice::from_ref(&a)).unwrap();
    ui.send("pointerDown", 1, &pair(400.0)).unwrap();
    ui.send("move", -1, &[a.clone(), pointer(1, "finger", Vec2::new(700.0, 400.0))]).unwrap();
    assert_eq!(ui.s.hud()["viewPreset"], "top");
    ui.send("move", -1, &pair(500.0)).unwrap();
    assert_eq!(ui.s.hud()["viewPreset"], Value::Null);
}

#[test]
fn join_preview_skips_isolated_lower_ids() {
    let mut ui = doc_with(vec![
        segment((100.0, 0.0), (110.0, 0.0)),
        segment((0.0, 0.0), (10.0, 0.0)),
        segment((10.0, 0.0), (20.0, 0.0)),
    ]);
    ui.tap_raw(5.0, 0.0);
    act(&mut ui, json!({"action": "setEntityConstruction", "construction": true})).unwrap();
    select_all(&mut ui);
    let base = ui.s.doc().entity(2).unwrap();
    let name = &ui.s.doc().layer(base.layer).unwrap().name;
    assert_eq!(summary(&ui)["joinCount"], 2);
    assert_eq!(summary(&ui)["joinBase"], json!({"layerName": name, "construction": true}));
    act(&mut ui, json!({"action": "join"})).unwrap();
    assert_eq!(summary(&ui)["construction"], true);
}

#[test]
fn view_presets_refit_and_fit_keeps_the_direction() {
    let mut ui = Ui::new();
    let view = |name: &str| json!({"action": "setView3D", "preset": name});
    assert_eq!(act(&mut ui, view("top")).unwrap_err().code, ErrorCode::InvalidEvent);
    assert!(ui.s.camera_3d().is_none());
    ui.s.set_view_mode("3d").unwrap();
    ui.tool("fit");
    let iso = ui.s.camera_3d().unwrap();
    assert_eq!((iso.yaw, iso.pitch), (0.55, 0.82));
    let (revision, layers) = (ui.s.hud()["docRevision"].clone(), ui.s.layers_revision());
    for (name, yaw, pitch) in [("top", 0.0, 85f64), ("front", 0.0, 5f64), ("right", std::f64::consts::FRAC_PI_2, 5f64)]
    {
        ui.send_ext("scroll", pointer(0, "mouse", Vec2::new(300.0, 300.0)), 0, 3.0);
        assert_eq!(act(&mut ui, view(name)), Ok(true));
        let c = ui.s.camera_3d().unwrap();
        assert_eq!((c.yaw, c.pitch), (yaw, pitch.to_radians()));
        assert_eq!((c.target, c.distance), (iso.target, iso.distance), "팬과 줌은 초기화한다");
        assert_eq!(act(&mut ui, view(name)), Ok(false));
    }
    // 자유롭게 돌린 방향은 맞춤 뒤에도 남고, 높이가 바뀌면 중심과 거리만 새로 맞춘다.
    ui.drag_raw(Vec2::new(500.0, 900.0), Vec2::new(700.0, 1000.0));
    assert_eq!(ui.s.hud()["viewPreset"], Value::Null);
    let turned = ui.s.camera_3d().unwrap();
    ui.submit("height", "90").unwrap();
    ui.tool("fit");
    let fitted = ui.s.camera_3d().unwrap();
    assert_eq!((fitted.yaw, fitted.pitch), (turned.yaw, turned.pitch));
    assert!(fitted.target.z == 45.0 && fitted.distance > iso.distance);
    ui.s.undo().unwrap();
    assert_eq!((&ui.s.hud()["docRevision"], ui.s.hud()["canUndo"] == false), (&revision, true));
    assert!(ui.s.layers_revision() > layers, "문서 상태가 오갔다");
    for bad in [view("back"), json!({"action": "setView3D"}), json!({"action": "setView3D", "preset": 1})] {
        assert_eq!(act(&mut ui, bad).unwrap_err().code, ErrorCode::InvalidEvent);
    }

    // 모델이 사라지면 오류를 알리고 보던 시점은 그대로 둔다.
    let before = ui.s.camera_3d();
    for layer in [1, 2] {
        ui.s.toggle_layer(layer, "visible", false).unwrap();
    }
    assert_eq!(act(&mut ui, view("top")).unwrap_err().code, ErrorCode::InvalidProfile);
    ui.tool_result("fit");
    assert_eq!(ui.s.camera_3d(), before);
    assert!(ui.s.hud()["solidSummary"].is_null());
}

/// 높이를 바꾼 직후의 HUD도 새 모델의 값이다.
#[test]
fn solid_summary_follows_the_document() {
    let mut ui = doc_with(vec![Geometry::rect_from_corners(Vec2::new(5.0, 5.0), Vec2::new(15.0, 25.0))]);
    assert!(ui.s.hud()["solidSummary"].is_null());
    ui.submit("height", "5").unwrap();
    ui.s.set_view_mode("3d").unwrap();
    let expect = |ui: &Ui, height: f64| {
        let s = ui.s.hud()["solidSummary"].clone();
        for (key, value) in [
            ("widthMm", 10.0),
            ("depthMm", 20.0),
            ("heightMm", height),
            ("volumeMm3", 200.0 * height),
            ("triangleCount", 12.0),
        ] {
            near(&s[key], value);
        }
    };
    expect(&ui, 5.0);
    for h in [6.0, 7.5, 40.0] {
        ui.submit("height", &h.to_string()).unwrap();
        expect(&ui, h);
    }
    let r = ui.s.undo();
    ui.s.finish(r).unwrap();
    expect(&ui, ui.s.doc().height_mm());
    act(&mut ui, json!({"action": "selectAll"})).unwrap();
    act(&mut ui, json!({"action": "setEntityConstruction", "construction": true})).unwrap();
    assert!(ui.s.hud()["solidSummary"].is_null(), "무효가 되면 이전 수치를 지운다");
    let r = ui.s.undo();
    ui.s.finish(r).unwrap();
    expect(&ui, ui.s.doc().height_mm());
}
