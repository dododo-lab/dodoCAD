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
}

/// UI 스레드와 공유하는 상태. JSON 조회는 큐를 기다리지 않고 최신 사본을 읽는다.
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
    fn publish(&self) {
        let s = &self.session;
        let hud = success(s.revision(), s.hud(), s.warnings());
        let layers = success(s.revision(), s.layers(), &[]);
        *lock(&self.shared.hud) = hud;
        *lock(&self.shared.layers) = layers;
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
    let shared = Arc::new(Shared {
        hud: Mutex::default(),
        layers: Mutex::default(),
        closed_generation: AtomicI64::new(0),
        frame_queued: AtomicBool::new(false),
    });
    let (tx, rx) = channel();
    let factory: BackendFactory = Box::new(factory);
    let for_worker = shared.clone();
    let (ready, started) = sync_channel(1);
    let spawned = std::thread::Builder::new().name("dodo-render".into()).spawn(move || {
        let worker = Worker {
            session: Session::new(f64::from(density)),
            factory: Some(factory),
            backend: None,
            attached: None,
            last_generation: 0,
            size: (0, 0),
            surface_failed: false,
            shared: for_worker,
        };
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
