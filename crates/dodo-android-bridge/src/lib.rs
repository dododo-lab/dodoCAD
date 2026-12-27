//! Android JNI 브리지.
//!
//! JNI와 창 취득만 플랫폼에 의존하고 세션·렌더 스레드·수명 관리는 호스트에서도 그대로 테스트한다.

pub mod engine;
mod jni_api;
pub mod protocol;
pub mod session;
#[cfg(target_os = "android")]
mod window_android;
