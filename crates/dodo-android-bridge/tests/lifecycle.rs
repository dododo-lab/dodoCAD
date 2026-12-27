//! 모의 창과 백엔드로 검사하는 표면 수명 규칙. 실제 Android 창 수명은 기기에서 따로 확인해야 한다.

use dodo_android_bridge::engine::{self, Backend};
use dodo_render::Frame;
use dodo_render::window::NativeWindow;
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle};
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[path = "../../dodo-core/examples/export_dwg_sample.rs"]
mod fixture;

struct FakeWindow(Arc<AtomicUsize>);
impl FakeWindow {
    fn open(live: &Arc<AtomicUsize>) -> Arc<dyn NativeWindow> {
        live.fetch_add(1, Ordering::SeqCst);
        Arc::new(Self(live.clone()))
    }
}
impl Drop for FakeWindow {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}
impl HasWindowHandle for FakeWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}
impl HasDisplayHandle for FakeWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::NotSupported)
    }
}

#[derive(Default)]
struct Log {
    events: Vec<String>,
    fail_render: bool,
    slow: Option<Duration>,
}
struct Mock {
    log: Arc<Mutex<Log>>,
    window: Option<Arc<dyn NativeWindow>>,
}
impl Backend for Mock {
    fn attach(&mut self, window: Arc<dyn NativeWindow>) -> Result<(), String> {
        self.window = Some(window);
        self.log.lock().unwrap().events.push("attach".into());
        Ok(())
    }
    fn resize(&mut self, w: u32, h: u32) -> Result<(), String> {
        self.log.lock().unwrap().events.push(format!("resize {w}x{h}"));
        Ok(())
    }
    fn render(&mut self, _: &Frame) -> Result<(), String> {
        assert!(self.window.is_some(), "창 없이 렌더했습니다");
        let slow = self.log.lock().unwrap().slow;
        if let Some(d) = slow {
            std::thread::sleep(d);
        }
        let mut log = self.log.lock().unwrap();
        log.events.push("render".into());
        if log.fail_render { Err("모의 실패".into()) } else { Ok(()) }
    }
    fn detach(&mut self) {
        self.window = None;
    }
}

struct Fixture {
    handle: i64,
    log: Arc<Mutex<Log>>,
    live: Arc<AtomicUsize>,
}
impl Fixture {
    fn new() -> Self {
        let log = Arc::new(Mutex::new(Log::default()));
        let for_backend = log.clone();
        let handle = engine::create_with(2.0, move || Box::new(Mock { log: for_backend, window: None }));
        assert!(handle > 0);
        Self { handle, log, live: Arc::default() }
    }
    fn open(&self, generation: i64) {
        engine::surface_created(self.handle, generation, FakeWindow::open(&self.live));
        engine::surface_changed(self.handle, generation, 1080, 1920, 2.0);
    }
    /// 큐를 비우고 HUD를 읽는다.
    fn sync(&self) -> Value {
        engine::request(self.handle, |s| Ok(s.hud())).parse().unwrap()
    }
    fn renders(&self) -> usize {
        self.log.lock().unwrap().events.iter().filter(|e| *e == "render").count()
    }
    fn live(&self) -> usize {
        self.live.load(Ordering::SeqCst)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        engine::destroy(self.handle);
    }
}

#[test]
fn destroyed_blocks_until_window_is_released() {
    let f = Fixture::new();
    f.log.lock().unwrap().slow = Some(Duration::from_millis(60));
    f.open(1);
    engine::render_frame(f.handle, 1, 1);
    engine::surface_destroyed(f.handle, 1);
    assert_eq!(f.live(), 0, "반환 시점에 창 참조가 남아 있으면 안 된다");
    engine::render_frame(f.handle, 1, 2);
    f.sync();
    assert!(f.renders() <= 1, "해제된 세대로 렌더했습니다");
    engine::surface_destroyed(f.handle, 1);
}

#[test]
fn twenty_reconnects_keep_document_and_leak_nothing() {
    let f = Fixture::new();
    engine::command(f.handle, |s| s.set_tool("line"));
    engine::request(f.handle, |s| {
        s.submit_dimension("absolute", "0,0")?;
        s.submit_dimension("absolute", "10,0").map(|()| Value::Null)
    });
    let before = f.sync()["data"]["docRevision"].clone();
    for generation in 1..=20 {
        f.open(generation);
        engine::render_frame(f.handle, generation, generation);
        f.sync();
        assert_eq!((f.renders(), f.live()), (generation as usize, 1), "재연결 뒤 첫 프레임을 그려야 한다");
        engine::surface_destroyed(f.handle, generation);
        assert_eq!(f.live(), 0);
    }
    assert_eq!(f.sync()["data"]["docRevision"], before);
}

#[test]
fn stale_generations_are_dropped() {
    let f = Fixture::new();
    f.open(5);
    // 교체: 새 세대가 오면 이전 창은 놓는다.
    f.open(6);
    f.sync();
    assert_eq!(f.live(), 1);
    // 늦게 도착한 옛 세대의 생성·변경·해제·프레임은 모두 무시한다.
    f.open(4);
    engine::surface_destroyed(f.handle, 5);
    engine::render_frame(f.handle, 5, 1);
    f.sync();
    assert_eq!((f.live(), f.renders()), (1, 0));
    engine::render_frame(f.handle, 6, 1);
    f.sync();
    assert_eq!(f.renders(), 1);
}

#[test]
fn zero_size_pauses_rendering_and_idle_frames_are_skipped() {
    let f = Fixture::new();
    f.open(1);
    engine::surface_changed(f.handle, 1, 0, 0, 2.0);
    engine::render_frame(f.handle, 1, 1);
    f.sync();
    assert_eq!(f.renders(), 0);
    engine::surface_changed(f.handle, 1, 800, 600, 2.0);
    for t in 0..5 {
        engine::render_frame(f.handle, 1, t);
        // finish()가 다시 그리기를 요청하지 않는 조회로 큐를 비운다.
        engine::surface_changed(f.handle, 99, 1, 1, 1.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(f.renders(), 1, "바뀐 것이 없으면 다시 그리지 않는다");
}

#[test]
fn destroy_is_idempotent_and_releases_open_window() {
    let f = Fixture::new();
    f.open(1);
    engine::destroy(f.handle);
    assert_eq!(f.live(), 0);
    engine::destroy(f.handle);
    f.open(2);
    assert_eq!(f.live(), 0, "해제된 핸들에 넘긴 창도 즉시 놓아야 한다");
    engine::render_frame(f.handle, 2, 0);
    engine::touch(f.handle, "{}".into());
    for text in
        [engine::hud_json(f.handle), engine::layers_json(f.handle), engine::request(f.handle, |_| Ok(Value::Null))]
    {
        let v: Value = text.parse().unwrap();
        assert_eq!((v["ok"].clone(), v["error"]["code"].clone()), (false.into(), "INVALID_HANDLE".into()));
        assert!(v["data"].is_null());
    }
    assert!(engine::export(f.handle, |s| s.export_dxf()).is_none());
    assert!(engine::export(f.handle, |s| s.export_pdf()).is_none());
}

#[test]
fn surface_failure_is_reported_and_recoverable() {
    let f = Fixture::new();
    f.log.lock().unwrap().fail_render = true;
    f.open(1);
    engine::render_frame(f.handle, 1, 1);
    // 아무 세대도 닫지 않으면서 큐가 빌 때까지 기다린다.
    engine::surface_destroyed(f.handle, 0);
    let hud: Value = engine::hud_json(f.handle).parse().unwrap();
    assert_eq!(hud["data"]["lastError"]["code"], "SURFACE_LOST");
    f.log.lock().unwrap().fail_render = false;
    f.open(100);
    engine::render_frame(f.handle, 100, 2);
    f.sync();
    assert_eq!(f.renders(), 2);
}

#[test]
fn panic_does_not_kill_session() {
    let f = Fixture::new();
    let v: Value = engine::request(f.handle, |_| panic!("의도한 패닉")).parse().unwrap();
    assert_eq!(v["error"]["code"], "INTERNAL");
    let hud = f.sync();
    assert_eq!(hud["ok"], true);
    assert_eq!(hud["data"]["name"], "Bracket_01");
}

#[test]
fn concurrent_calls_during_destroy_do_not_deadlock() {
    for _ in 0..20 {
        let f = Fixture::new();
        let h = f.handle;
        f.open(1);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(move || {
                    for i in 0..20 {
                        engine::render_frame(h, 1, i);
                        engine::request(h, |s| Ok(s.layers()));
                    }
                });
            }
            s.spawn(move || engine::destroy(h));
        });
        assert_eq!(f.live(), 0);
    }
}

/// 신규 명령의 응답 봉투와, 응답 직후 읽은 HUD·레이어의 revision이 일치하는지 검사한다.
#[test]
fn new_requests_follow_the_envelope() {
    let f = Fixture::new();
    let parse = |text: String| text.parse::<Value>().unwrap();
    let ok = |v: &Value, changed: bool| {
        assert_eq!((v["version"].as_i64(), v["ok"].as_bool()), (Some(1), Some(true)), "{v}");
        assert_eq!(v["data"]["changed"], changed);
        assert_eq!(parse(engine::hud_json(f.handle))["revision"], v["revision"]);
        // 레이어는 바뀔 때만 다시 게시하므로 그 시점의 revision을 유지한다. 내용은 언제나 최신이다.
        let layers = parse(engine::layers_json(f.handle));
        assert!(layers["revision"].as_u64() <= v["revision"].as_u64());
        assert_eq!(layers["data"], parse(engine::request(f.handle, |s| Ok(s.layers())))["data"]);
        layers["revision"] == v["revision"]
    };
    let step = |mm: f64| parse(engine::request(f.handle, move |s| s.set_grid_step(mm).map(engine::changed)));
    assert!(!ok(&step(25.0), true), "레이어와 무관한 명령");
    ok(&step(25.0), false);
    let failed = step(f64::NAN);
    assert!(failed["ok"] == false && failed["data"].is_null() && failed["error"]["field"] == "stepMm");
    assert!(ok(&parse(engine::request(f.handle, |s| s.add_layer("배관", "#C19AFF").map(engine::changed))), true));
    assert!(ok(&parse(engine::request(f.handle, |s| s.delete_layer(9).map(engine::changed))), true));
    engine::command(f.handle, |s| s.set_tool("text"));
    engine::command(f.handle, |s| s.submit_dimension("absolute", "1,2"));
    let place = || parse(engine::request(f.handle, |s| s.submit_text("가", 5.0, 0.0).map(|()| engine::changed(true))));
    ok(&place(), true);
    assert_eq!(place()["error"]["code"], "INVALID_EVENT");
}

/// 표면을 만들기 전, 연결된 동안, 다시 만든 뒤와 종료한 뒤의 DWG 가져오기.
#[test]
fn dwg_import_survives_surface_lifecycle() {
    let f = Fixture::new();
    let data =
        acadrust::DwgWriter::write_to_vec(&fixture::sample(acadrust::types::DxfVersion::AC1032).unwrap()).unwrap();
    let import = |data: &[u8]| {
        let data = data.to_vec();
        let text = engine::request(f.handle, move |s| s.import_dwg(&data).map(|()| engine::changed(true)));
        text.parse::<Value>().unwrap()
    };
    let first = import(&data);
    assert_eq!((first["ok"].as_bool(), first["data"]["changed"].as_bool()), (Some(true), Some(true)));
    assert!(first["warnings"].as_array().unwrap().is_empty(), "표본 DWG는 경고 없이 열린다: {}", first["warnings"]);
    let mut revision = f.sync()["data"]["docRevision"].clone();
    for generation in 1..=5 {
        f.open(generation);
        assert_eq!(import(&data)["ok"], true);
        let next = f.sync()["data"]["docRevision"].clone();
        assert_ne!(next, revision, "반복해서 열면 매번 새 문서다");
        revision = next;
        engine::render_frame(f.handle, generation, generation);
        let failed = import(b"AC1032 broken");
        assert_eq!((failed["ok"].as_bool(), failed["error"]["code"].as_str()), (Some(false), Some("DXF_IO")));
        engine::surface_destroyed(f.handle, generation);
        assert_eq!((f.sync()["data"]["docRevision"].clone(), f.live()), (revision.clone(), 0));
    }
    assert_eq!(f.renders(), 5);
    engine::destroy(f.handle);
    assert_eq!(import(&data)["error"]["code"], "INVALID_HANDLE");
}

/// v1.5의 범용 액션도 같은 봉투를 쓰고, 응답 직후 읽은 HUD에 결과가 있다.
#[test]
fn execute_action_follows_the_envelope() {
    let f = Fixture::new();
    let run = |text: &'static str| -> Value {
        engine::request(f.handle, move |s| s.execute_action(text).map(engine::changed)).parse().unwrap()
    };
    let hud = || engine::hud_json(f.handle).parse::<Value>().unwrap();
    let revision = hud()["data"]["docRevision"].clone();
    for changed in [true, false] {
        let v = run(r#"{"action":"selectAll"}"#);
        assert_eq!((v["version"].as_i64(), v["ok"].as_bool(), v["error"].is_null()), (Some(1), Some(true), true));
        assert_eq!(v["data"], serde_json::json!({"changed": changed}));
        assert_eq!(hud()["revision"], v["revision"]);
    }
    assert!(hud()["data"]["selectionSummary"]["count"].as_u64().unwrap() > 1);
    assert_eq!(hud()["data"]["docRevision"], revision);
    let failed = run(r#"{"action":"rectangularArray","rows":0,"cols":2,"dx":1,"dy":1}"#);
    assert!(failed["ok"] == false && failed["data"].is_null());
    assert_eq!(
        (failed["error"]["code"].as_str(), failed["error"]["field"].as_str()),
        (Some("INVALID_DIMENSION"), Some("rows"))
    );
    assert_eq!(hud()["data"]["lastError"]["message"], failed["error"]["message"]);
    engine::destroy(f.handle);
    assert_eq!(run(r#"{"action":"selectAll"}"#)["error"]["code"], "INVALID_HANDLE");
}
