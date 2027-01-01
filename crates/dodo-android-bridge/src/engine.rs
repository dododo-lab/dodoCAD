//! 세션마다 하나인 렌더 스레드와 핸들 레지스트리.
//!
//! 모든 명령은 한 큐에서 순서대로 처리한다. UI 스레드는 GPU를 기다리지 않으며, 창 해제와 세션
//! 해제만 정리가 끝날 때까지 동기화한다.

use crate::protocol::{ApiError, ErrorCode, TouchEvent, failure, success};
use crate::session::Session;
use dodo_render::Frame;
use dodo_render::window::{NativeWindow, WindowRenderer};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

/// 렌더 대상 추상화. 호스트 테스트는 모의 구현으로 수명 규칙을 검사한다.
pub trait Backend {
    fn attach(&mut self, window: Arc<dyn NativeWindow>) -> Result<(), String>;
    fn resize(&mut self, width: u32, height: u32) -> Result<(), String>;
    fn render(&mut self, frame: &Frame) -> Result<(), String>;
    /// 창에 대한 모든 참조를 놓은 뒤 반환해야 한다.
    fn detach(&mut self);
}

impl Backend for WindowRenderer {
    fn attach(&mut self, window: Arc<dyn NativeWindow>) -> Result<(), String> {
        WindowRenderer::attach(self, window).map_err(|e| e.to_string())
    }
    fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        WindowRenderer::resize(self, width, height).map_err(|e| e.to_string())
    }
    fn render(&mut self, frame: &Frame) -> Result<(), String> {
        WindowRenderer::render(self, frame).map(|_| ()).map_err(|e| e.to_string())
    }
    fn detach(&mut self) {
        WindowRenderer::detach(self);
    }
}

type BackendFactory = Box<dyn FnOnce() -> Box<dyn Backend> + Send>;
type Job = Box<dyn FnOnce(&mut Worker) + Send>;

/// 렌더 스레드가 소유하는 상태.
struct Worker {
    session: Session,
    factory: Option<BackendFactory>,
    backend: Option<Box<dyn Backend>>,
    attached: Option<i64>,
    last_generation: i64,
    size: (u32, u32),
    surface_failed: bool,
    shared: Arc<Shared>,
    /// 마지막으로 게시한 HUD와 레이어의 리비전. 아직 게시하지 않았으면 `None`이다.
    /// HUD는 그리면서 새로 만든 모델의 요약도 실으므로 모델의 번호까지 본다.
    published_hud_rev: Option<(Published, Option<u64>)>,
    published_layers_rev: Option<Published>,
}

/// (세션 번호, 리비전). 세션을 바꾸면 리비전이 같은 숫자로 다시 시작해도 다른 값이 된다.
type Published = (u64, u64);

/// UI 스레드와 공유하는 상태. JSON 조회는 큐를 기다리지 않고 최신 사본을 읽는다.
#[derive(Default)]
struct Shared {
    hud: Mutex<String>,
    layers: Mutex<String>,
    /// 이 값 이하의 세대는 이미 해제됐다.
    closed_generation: AtomicI64,
    frame_queued: AtomicBool,
}

struct Handle {
    jobs: Mutex<Sender<Job>>,
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

static REGISTRY: LazyLock<Mutex<HashMap<i64, Arc<Handle>>>> = LazyLock::new(Default::default);
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn get(handle: i64) -> Option<Arc<Handle>> {
    lock(&REGISTRY).get(&handle).cloned()
}

fn invalid_handle() -> String {
    failure(0, &ApiError::new(ErrorCode::InvalidHandle, "이미 닫힌 세션입니다"))
}

impl Worker {
    fn new(session: Session, factory: BackendFactory, shared: Arc<Shared>) -> Self {
        Self {
            session,
            factory: Some(factory),
            backend: None,
            attached: None,
            last_generation: 0,
            size: (0, 0),
            surface_failed: false,
            shared,
            published_hud_rev: None,
            published_layers_rev: None,
        }
    }

    /// 마지막 게시 이후 바뀐 것만 직렬화해 게시하고, (HUD, 레이어)를 새로 썼는지 돌려준다.
    ///
    /// 레이어 응답의 `revision`은 그 목록을 게시한 시점의 값이다. 목록이 그대로면 문자열도 그대로라
    /// 화면이 다시 해석하지 않는다.
    fn publish(&mut self) -> (bool, bool) {
        // 높이나 문서가 바뀐 직후에도 이전 모델의 요약을 게시하지 않는다.
        self.session.sync_model();
        let s = &self.session;
        let hud = Some(((s.id(), s.revision()), s.solid_revision()));
        let layers = Some((s.id(), s.layers_revision()));
        let changed = (hud != self.published_hud_rev, layers != self.published_layers_rev);
        if changed.0 {
            let text = success(s.revision(), s.hud(), s.warnings());
            *lock(&self.shared.hud) = text;
            self.published_hud_rev = hud;
        }
        if changed.1 {
            let text = success(s.revision(), s.layers(), &[]);
            *lock(&self.shared.layers) = text;
            self.published_layers_rev = layers;
        }
        changed
    }

    fn surface_error(&mut self, message: String) {
        log::error!("표면 오류: {message}");
        self.surface_failed = true;
        let _ = self.session.finish(Err(ApiError::new(ErrorCode::SurfaceLost, message)));
    }

    fn surface_created(&mut self, generation: i64, window: Arc<dyn NativeWindow>) {
        let closed = self.shared.closed_generation.load(Ordering::Acquire);
        if generation <= self.last_generation || generation <= closed {
            return; // 늦게 도착한 세대. window는 여기서 드롭되어 참조를 돌려준다.
        }
        self.detach();
        self.last_generation = generation;
        if let Some(factory) = self.factory.take() {
            self.backend = Some(factory());
        }
        let Some(backend) = &mut self.backend else { return };
        match backend.attach(window) {
            Ok(()) => {
                self.attached = Some(generation);
                self.surface_failed = false;
                self.session.request_render();
            }
            Err(e) => self.surface_error(e),
        }
    }

    fn surface_changed(&mut self, generation: i64, width: u32, height: u32, density: f64) {
        if self.attached != Some(generation) {
            return;
        }
        self.size = (width, height);
        if let Some(Err(e)) = self.backend.as_mut().map(|b| b.resize(width, height)) {
            self.surface_error(e);
            return;
        }
        self.surface_failed = false;
        if width > 0 && height > 0 {
            self.session.set_viewport(width, height, density);
        }
        self.session.request_render();
    }

    fn detach(&mut self) {
        if let Some(b) = &mut self.backend {
            b.detach();
        }
        self.attached = None;
        self.size = (0, 0);
    }

    fn render(&mut self, generation: i64, frame_ns: i64) {
        self.session.tick(frame_ns);
        let live = self.attached == Some(generation)
            && generation > self.shared.closed_generation.load(Ordering::Acquire)
            && self.size.0 > 0
            && self.size.1 > 0
            && !self.surface_failed;
        // 바뀐 것이 없으면 이전 프레임을 그대로 둔다. 창이 없는 동안의 요청은 재연결 때까지 남긴다.
        if !live || !self.session.take_render_request() {
            return;
        }
        let Some(backend) = &mut self.backend else { return };
        if let Err(e) = self.session.with_frame(|f| backend.render(f)) {
            self.surface_error(e);
        }
    }
}

fn run(mut worker: Worker, jobs: Receiver<Job>) {
    for job in jobs {
        if catch_unwind(AssertUnwindSafe(|| job(&mut worker))).is_err() {
            let error = ApiError::new(ErrorCode::Internal, "내부 오류가 발생했습니다. 도면은 유지됩니다");
            let _ = worker.session.finish(Err(error));
            // 리비전을 올리기 전에 멈췄을 수 있으므로 모두 다시 게시한다.
            (worker.published_hud_rev, worker.published_layers_rev) = (None, None);
        }
        worker.publish();
    }
    worker.detach();
}

impl Handle {
    fn post(&self, job: impl FnOnce(&mut Worker) + Send + 'static) -> bool {
        lock(&self.jobs).send(Box::new(job)).is_ok()
    }

    /// 앞선 명령이 모두 끝난 뒤 실행하고 결과를 기다린다. 패닉이나 종료면 `None`.
    fn call<T: Send + 'static>(&self, job: impl FnOnce(&mut Worker) -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = sync_channel(1);
        let sent = self.post(move |w| {
            let value = job(w);
            // 응답을 받은 쪽이 곧바로 HUD를 읽어도 최신 상태가 보이게 한다.
            w.publish();
            let _ = tx.send(value);
        });
        if sent { rx.recv().ok() } else { None }
    }
}

// ── JNI와 테스트가 함께 쓰는 세션 API ─────────────────────────────

pub fn create(density: f32) -> i64 {
    create_with(density, || Box::new(WindowRenderer::default()))
}

pub fn create_with(density: f32, factory: impl FnOnce() -> Box<dyn Backend> + Send + 'static) -> i64 {
    let shared = Arc::<Shared>::default();
    let (tx, rx) = channel();
    let factory: BackendFactory = Box::new(factory);
    let for_worker = shared.clone();
    let (ready, started) = sync_channel(1);
    let spawned = std::thread::Builder::new().name("dodo-render".into()).spawn(move || {
        let mut worker = Worker::new(Session::new(f64::from(density)), factory, for_worker);
        worker.publish();
        let _ = ready.send(());
        run(worker, rx);
    });
    let Ok(thread) = spawned else { return 0 };
    if started.recv().is_err() {
        return 0;
    }
    let id = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let handle = Handle { jobs: Mutex::new(tx), shared, thread: Mutex::new(Some(thread)) };
    lock(&REGISTRY).insert(id, Arc::new(handle));
    id
}

/// 남은 창까지 정리하고 스레드가 끝난 뒤 반환한다. 이미 해제한 핸들은 무시한다.
pub fn destroy(handle: i64) {
    let Some(h) = lock(&REGISTRY).remove(&handle) else { return };
    h.shared.closed_generation.store(i64::MAX, Ordering::Release);
    // 송신부를 끊으면 스레드가 남은 작업을 마치고 종료한다.
    *lock(&h.jobs) = channel().0;
    if let Some(t) = lock(&h.thread).take() {
        let _ = t.join();
    }
}

pub fn surface_created(handle: i64, generation: i64, window: Arc<dyn NativeWindow>) {
    if let Some(h) = get(handle) {
        h.post(move |w| w.surface_created(generation, window));
    }
}

pub fn surface_changed(handle: i64, generation: i64, width: i32, height: i32, density: f32) {
    let (width, height) = (width.max(0) as u32, height.max(0) as u32);
    if let Some(h) = get(handle) {
        h.post(move |w| w.surface_changed(generation, width, height, f64::from(density)));
    }
}

/// 반환하면 렌더 스레드가 그 세대의 창을 더 이상 참조하지 않는다.
pub fn surface_destroyed(handle: i64, generation: i64) {
    let Some(h) = get(handle) else { return };
    // 큐에 쌓인 이 세대의 프레임은 실행 시점에 이 값을 보고 버려진다.
    h.shared.closed_generation.fetch_max(generation, Ordering::AcqRel);
    h.call(move |w| {
        if w.attached.is_some_and(|g| g <= generation) {
            w.detach();
        }
    });
}

pub fn render_frame(handle: i64, generation: i64, frame_ns: i64) {
    let Some(h) = get(handle) else { return };
    // 이전 프레임이 아직 대기 중이면 새로 쌓지 않는다.
    if h.shared.frame_queued.swap(true, Ordering::AcqRel) {
        return;
    }
    h.post(move |w| {
        w.shared.frame_queued.store(false, Ordering::Release);
        w.render(generation, frame_ns);
    });
}

/// 반환값이 없는 명령. 오류는 HUD의 `lastError`로 알린다.
pub fn command(handle: i64, f: impl FnOnce(&mut Session) -> Result<(), ApiError> + Send + 'static) {
    if let Some(h) = get(handle) {
        h.post(move |w| {
            let result = f(&mut w.session);
            let _ = w.session.finish(result);
        });
    }
}

pub fn touch(handle: i64, event: String) {
    command(handle, move |s| s.touch_event(&TouchEvent::parse(&event)?));
}

/// 결과를 JSON 응답으로 돌려주는 명령.
pub fn request(handle: i64, f: impl FnOnce(&mut Session) -> Result<Value, ApiError> + Send + 'static) -> String {
    let Some(h) = get(handle) else { return invalid_handle() };
    h.call(move |w| match f(&mut w.session) {
        Ok(data) => {
            let _ = w.session.finish(Ok(()));
            success(w.session.revision(), data, w.session.warnings())
        }
        Err(e) => {
            let _ = w.session.finish(Err(e.clone()));
            failure(w.session.revision(), &e)
        }
    })
    .unwrap_or_else(|| failure(0, &ApiError::new(ErrorCode::Internal, "명령을 처리하지 못했습니다")))
}

pub fn changed(value: bool) -> Value {
    json!({ "changed": value })
}

/// 바이너리 내보내기. 실패하면 `None`이고 이유는 HUD에 남는다.
pub fn export(
    handle: i64,
    f: impl FnOnce(&mut Session) -> Result<Vec<u8>, ApiError> + Send + 'static,
) -> Option<Vec<u8>> {
    get(handle)?.call(move |w| {
        let result = f(&mut w.session);
        let _ = w.session.finish(result.as_ref().map(|_| ()).map_err(Clone::clone));
        result.ok()
    })?
}

pub fn hud_json(handle: i64) -> String {
    get(handle).map_or_else(invalid_handle, |h| lock(&h.shared.hud).clone())
}

pub fn layers_json(handle: i64) -> String {
    get(handle).map_or_else(invalid_handle, |h| lock(&h.shared.layers).clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dodo_core::{Document, json_io};

    struct Fixture {
        w: Worker,
    }

    impl Fixture {
        fn new() -> Self {
            let factory: BackendFactory = Box::new(|| Box::new(WindowRenderer::default()));
            let mut session = Session::new(2.0);
            session.set_viewport(1600, 2400, 2.0);
            let mut w = Worker::new(session, factory, Arc::default());
            assert_eq!(w.publish(), (true, true), "처음에는 모두 게시한다");
            Self { w }
        }
        /// 명령 하나를 실행한 뒤의 게시 결과.
        fn after(&mut self, f: impl FnOnce(&mut Session) -> Result<(), ApiError>) -> (bool, bool) {
            let result = f(&mut self.w.session);
            let _ = self.w.session.finish(result);
            self.w.publish()
        }
        fn touch(&mut self, action: &str, x: f64, scroll: f64, ns: i64) -> (bool, bool) {
            let event = json!({"version": 1, "action": action, "changedId": -1, "timeNs": ns, "scrollY": scroll,
                "pointers": [{"id": 0, "tool": "mouse", "xPx": x, "yPx": 900.0}]});
            self.after(|s| s.touch_event(&TouchEvent::parse(&event.to_string())?))
        }
        fn hud(&self) -> Value {
            lock(&self.w.shared.hud).parse().unwrap()
        }
        fn layers(&self) -> Value {
            lock(&self.w.shared.layers).parse().unwrap()
        }
    }

    #[test]
    fn same_revision_is_not_serialized_again() {
        let mut f = Fixture::new();
        for _ in 0..5 {
            assert_eq!(f.w.publish(), (false, false));
            f.w.session.tick(1);
            f.w.session.request_render();
        }
        assert_eq!(f.w.publish(), (false, false), "그리기 요청만으로는 게시하지 않는다");
    }

    #[test]
    fn cursor_and_zoom_never_serialize_layers() {
        let mut f = Fixture::new();
        assert_eq!(f.after(|s| s.set_tool("line")), (true, false));
        let before = lock(&f.w.shared.layers).clone();
        let zoom = f.hud()["data"]["zoomPxPerMm"].as_f64().unwrap();
        for i in 0..20 {
            assert_eq!(f.touch("hover", 300.0 + f64::from(i) * 9.0, 0.0, i64::from(i)), (true, false));
        }
        assert_eq!(f.touch("scroll", 500.0, 2.0, 30), (true, false));
        assert!(!f.hud()["data"]["cursor"].is_null() && f.hud()["data"]["zoomPxPerMm"].as_f64().unwrap() > zoom);
        assert_eq!(*lock(&f.w.shared.layers), before, "문자열까지 그대로다");
    }

    #[test]
    fn layer_changes_publish_the_new_list() {
        let mut f = Fixture::new();
        type Step = fn(&mut Session) -> Result<(), ApiError>;
        let steps: [Step; 9] = [
            |s| s.toggle_layer(2, "visible", false).map(drop),
            |s| s.toggle_layer(2, "locked", true).map(drop),
            |s| s.toggle_layer(3, "active", true).map(drop),
            |s| s.add_layer("배관", "#C19AFF").map(drop),
            |s| s.delete_layer(4).map(drop),
            |s| s.undo(),
            |s| s.redo(),
            |s| s.import_document(&json_io::save(&Document::new("새")).unwrap()),
            |s| s.import_dxf(&dodo_core::dxf_io::export(&dodo_core::sample::bracket()).unwrap().0),
        ];
        for (i, step) in steps.into_iter().enumerate() {
            assert_eq!(f.after(step), (true, true), "단계 {i}");
            assert_eq!(f.layers()["data"], f.w.session.layers());
            assert_eq!(f.layers()["revision"], f.hud()["revision"], "게시한 시점의 리비전");
        }
        // 값이 그대로이거나 거부된 명령은 목록을 다시 만들지 않는다.
        assert_eq!(f.after(|s| s.toggle_layer(1, "visible", true).map(drop)), (true, false));
        assert_eq!(f.after(|s| s.toggle_layer(999, "visible", true).map(drop)), (true, false));
        assert_eq!(f.after(|s| s.add_layer("", "#C19AFF").map(drop)), (true, false));
        assert!(!f.hud()["data"]["lastError"].is_null(), "거부된 이유는 HUD로 게시한다");
        // 형상만 되돌리는 실행 취소는 레이어별 개수를 바꾼다.
        f.after(|s| s.set_tool("line"));
        f.after(|s| s.submit_dimension("absolute", "0,0"));
        f.after(|s| s.submit_dimension("absolute", "10,0"));
        assert_eq!(f.after(Session::undo), (true, true), "객체 수가 달라진다");
    }

    /// 객체 수까지 싣지만 포인터·시점·선택은 레이어를 다시 세거나 게시하지 않는다.
    #[test]
    fn pointer_work_never_counts_entities_again() {
        let mut f = Fixture::new();
        f.after(|s| s.set_tool("select"));
        let (revision, text) = (f.w.session.layers_revision(), lock(&f.w.shared.layers).clone());
        for i in 0..1_000 {
            let x = 200.0 + f64::from(i % 400) * 3.0;
            let published = match i % 4 {
                0 => f.touch("hover", x, 0.0, i64::from(i)),
                1 => f.touch("scroll", x, if i % 8 < 4 { 0.5 } else { -0.5 }, i64::from(i)),
                2 => {
                    f.touch("down", x, 0.0, i64::from(i));
                    f.touch("up", x, 0.0, i64::from(i))
                }
                _ => f.after(|s| s.execute_action(r#"{"action":"selectAll"}"#).map(drop)),
            };
            assert!(!published.1, "{i}");
        }
        assert_eq!((f.w.session.layers_revision(), &*lock(&f.w.shared.layers)), (revision, &text));
    }

    /// 개수를 바꾸는 모든 편집은 정확히 한 번 게시한다.
    #[test]
    fn entity_counts_are_published_with_every_edit() {
        let mut f = Fixture::new();
        let act = |text: &'static str| move |s: &mut Session| s.execute_action(text).map(drop);
        let total = |f: &Fixture| {
            let layers = f.layers()["data"]["layers"].clone();
            let counts: Vec<u64> =
                layers.as_array().unwrap().iter().map(|l| l["entityCount"].as_u64().unwrap()).collect();
            assert_eq!(counts.iter().sum::<u64>(), f.hud()["data"]["entityCount"]);
            counts
        };
        let start = total(&f);
        assert_eq!(f.after(act(r#"{"action":"selectAll"}"#)), (true, false));
        let revision = f.w.session.layers_revision();
        assert_eq!(f.after(act(r#"{"action":"explode"}"#)), (true, true));
        assert_eq!(f.w.session.layers_revision(), revision + 1);
        assert_ne!(total(&f), start);
        assert_eq!(f.after(act(r#"{"action":"join"}"#)), (true, true));
        total(&f);
        assert_eq!(f.after(act(r#"{"action":"setEntityLayer","layerId":5}"#)), (true, true));
        total(&f);
        assert_eq!(f.after(act(r#"{"action":"setEntityLayer","layerId":5}"#)), (true, false));
        assert_eq!(f.after(|s| s.set_tool("delete")), (true, true));
        total(&f);
        for _ in 0..4 {
            assert_eq!(f.after(Session::undo), (true, true));
        }
        assert_eq!(total(&f), start);
        assert_eq!(f.after(Session::redo), (true, true));
        // 이력 위치가 같은 다른 도면.
        f.after(|s| s.import_document(&json_io::save(&Document::new("새")).unwrap()));
        assert_eq!(total(&f).iter().sum::<u64>(), 0);
    }

    /// 그리면서 처음 만든 모델의 요약은 한 번만 다시 게시한다.
    #[test]
    fn model_built_while_drawing_is_published_once() {
        let mut f = Fixture::new();
        assert!(f.hud()["data"]["solidSummary"].is_null());
        f.w.session.with_frame(|_| ());
        assert_eq!(f.w.publish(), (true, false));
        assert!(f.hud()["data"]["solidSummary"]["volumeMm3"].as_f64().unwrap() > 0.0);
        f.w.session.with_frame(|_| ());
        assert_eq!(f.w.publish(), (false, false));
    }

    /// 새 세션의 리비전이 이전 세션과 같은 숫자여도 두 캐시를 모두 버린다.
    #[test]
    fn replaced_session_with_equal_revisions_is_published() {
        let mut f = Fixture::new();
        let (revision, layers) = (f.w.session.revision(), f.w.session.layers_revision());
        let mut next = Session::new(2.0);
        next.set_viewport(800, 600, 2.0);
        assert_eq!((next.revision(), next.layers_revision()), (revision, layers));
        let zoom = f.hud()["data"]["zoomPxPerMm"].clone();
        f.w.session = next;
        assert_eq!(f.w.publish(), (true, true));
        assert_ne!(f.hud()["data"]["zoomPxPerMm"], zoom);
        assert_eq!(f.w.publish(), (false, false));
    }

    /// 경고와 햅틱처럼 문서 밖의 변화도 빠뜨리지 않는다.
    #[test]
    fn warnings_and_haptics_are_not_missed() {
        let mut f = Fixture::new();
        assert_eq!(f.after(|s| s.export_dxf().map(drop)), (true, false));
        assert_eq!(f.hud()["warnings"].as_array().unwrap().len(), 1);
        assert_eq!(f.after(|s| s.set_tool("circle")), (true, false));
        assert_eq!(f.hud()["data"]["haptic"]["kind"], "tool");
        f.w.surface_error("모의".into());
        assert_eq!(f.w.publish(), (true, false));
        assert_eq!(f.hud()["data"]["lastError"]["code"], "SURFACE_LOST");
    }
}
