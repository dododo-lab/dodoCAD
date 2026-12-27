//! `ANativeWindow` 참조 하나를 소유하는 RAII 래퍼.

use jni::objects::JObject;
use jni::{Env, sys};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle,
    RawWindowHandle, WindowHandle,
};
use std::ptr::NonNull;

pub struct AndroidWindow(NonNull<ndk_sys::ANativeWindow>);

// SAFETY: ANativeWindow의 참조 수는 원자적이며 창 큐 함수는 스레드 안전하다.
// 렌더링은 렌더 스레드 하나에서만 한다.
unsafe impl Send for AndroidWindow {}
unsafe impl Sync for AndroidWindow {}

impl AndroidWindow {
    /// Surface가 이미 무효이면 `None`.
    pub fn from_surface(env: &Env, surface: &JObject) -> Option<Self> {
        if surface.is_null() {
            return None;
        }
        // SAFETY: 현재 스레드의 유효한 JNIEnv와 null이 아닌 Surface 지역 참조를 넘긴다.
        // 이 함수는 참조 하나를 취득해 돌려주며 Drop에서 반납한다. JNIEnv는 보관하지 않는다.
        let window = unsafe {
            ndk_sys::ANativeWindow_fromSurface(env.get_raw() as *mut sys::JNIEnv as *mut _, surface.as_raw() as *mut _)
        };
        NonNull::new(window).map(Self)
    }
}

impl Drop for AndroidWindow {
    fn drop(&mut self) {
        // SAFETY: from_surface에서 취득한 참조를 정확히 한 번 반납한다.
        unsafe { ndk_sys::ANativeWindow_release(self.0.as_ptr()) }
    }
}

impl HasWindowHandle for AndroidWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(self.0.cast()));
        // SAFETY: self가 살아 있는 동안 창 참조가 유효하다.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for AndroidWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        // SAFETY: Android 디스플레이 핸들은 데이터를 갖지 않는다.
        Ok(unsafe { DisplayHandle::borrow_raw(AndroidDisplayHandle::new().into()) })
    }
}
