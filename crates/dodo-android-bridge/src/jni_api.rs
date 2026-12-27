//! `com.dodocad.app.NativeBridge`의 네이티브 메서드.
//!
//! `native_method!`가 시그니처를 컴파일 시점에 검사하고 패닉을 잡아 JNI 경계를 넘지 못하게 한다.

use crate::engine;
use jni::errors::{Error, LogErrorAndDefault};
use jni::objects::{JByteArray, JObject, JString};
use jni::sys::{JNI_ERR, JNI_VERSION_1_6, jboolean, jdouble, jfloat, jint, jlong};
use jni::{Env, JavaVM, NativeMethod, jni_str, native_method};

type R<T> = Result<T, Error>;

macro_rules! methods {
    ($([$($signature:tt)*])*) => {
        &[$(native_method! { $($signature)*, error_policy = LogErrorAndDefault }),*]
    };
}

const METHODS: &[NativeMethod] = methods![
    [fn native_create(density: jfloat) -> jlong]
    [fn native_destroy(handle: jlong)]
    [fn native_on_surface_created(handle: jlong, surface: android.view.Surface, generation: jlong)]
    [fn native_on_surface_changed(handle: jlong, generation: jlong, width_px: jint, height_px: jint, density: jfloat)]
    [fn native_on_surface_destroyed(handle: jlong, generation: jlong)]
    [fn native_render_frame(handle: jlong, generation: jlong, frame_time_ns: jlong)]
    [fn native_on_touch_event(handle: jlong, event_json: JString)]
    [fn native_set_tool(handle: jlong, tool: JString)]
    [fn native_submit_dimension(handle: jlong, field: JString, value: JString) -> JString]
    [fn native_toggle_snap(handle: jlong, kind: JString, enabled: jboolean)]
    [fn native_undo(handle: jlong)]
    [fn native_redo(handle: jlong)]
    [fn native_set_view_mode(handle: jlong, mode: JString)]
    [fn native_import_dxf(handle: jlong, data: jbyte[]) -> JString]
    [fn native_export_dxf(handle: jlong) -> jbyte[]]
    [fn native_export_stl(handle: jlong) -> jbyte[]]
    [fn native_get_hud_state_json(handle: jlong) -> JString]
    [fn native_get_layers_json(handle: jlong) -> JString]
    [fn native_toggle_layer(handle: jlong, layer_id: jlong, property: JString, enabled: jboolean) -> JString]
    [fn native_export_document(handle: jlong) -> jbyte[]]
    [fn native_import_document(handle: jlong, data: jbyte[]) -> JString]
    [fn native_submit_text(handle: jlong, content: JString, height_mm: jdouble, rotation_deg: jdouble) -> JString]
    [fn native_add_layer(handle: jlong, name: JString, color_hex: JString) -> JString]
    [fn native_delete_layer(handle: jlong, layer_id: jlong) -> JString]
    [fn native_set_grid_step(handle: jlong, step_mm: jdouble) -> JString]
    [fn native_export_pdf(handle: jlong) -> jbyte[]]
    [fn native_import_dwg(handle: jlong, data: jbyte[]) -> JString]
    [fn native_export_pdf_with_options(handle: jlong, options_json: JString) -> jbyte[]]
    [fn native_execute_action(handle: jlong, action_json: JString) -> JString]
];

/// 라이브러리를 읽을 때 모든 메서드를 등록한다. Kotlin 선언과 이름·시그니처가 하나라도 다르면
/// `System.loadLibrary`가 즉시 실패하므로 불일치가 호출 시점까지 숨지 않는다.
#[unsafe(no_mangle)]
pub extern "system" fn JNI_OnLoad(vm: *mut jni::sys::JavaVM, _reserved: *mut std::ffi::c_void) -> jint {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default().with_tag("dodoCAD").with_max_level(log::LevelFilter::Info),
    );
    if vm.is_null() {
        return JNI_ERR;
    }
    // SAFETY: JVM이 넘긴 유효한 JavaVM 포인터다.
    let vm = unsafe { JavaVM::from_raw(vm) };
    let registered = vm.attach_current_thread(|env| -> R<()> {
        // SAFETY: METHODS는 모두 인스턴스 메서드이며 native_method!가 시그니처를 검사했다.
        unsafe { env.register_native_methods(jni_str!("com/dodocad/app/NativeBridge"), METHODS) }
    });
    match registered {
        Ok(()) => JNI_VERSION_1_6,
        Err(e) => {
            log::error!("네이티브 메서드를 등록할 수 없습니다: {e}");
            JNI_ERR
        }
    }
}

fn native_create(_: &mut Env, _: JObject, density: jfloat) -> R<jlong> {
    Ok(engine::create(density))
}

fn native_destroy(_: &mut Env, _: JObject, handle: jlong) -> R<()> {
    engine::destroy(handle);
    Ok(())
}

#[cfg_attr(not(target_os = "android"), allow(unused_variables))]
fn native_on_surface_created(env: &mut Env, _: JObject, handle: jlong, surface: JObject, generation: jlong) -> R<()> {
    #[cfg(target_os = "android")]
    match crate::window_android::AndroidWindow::from_surface(env, &surface) {
        Some(window) => engine::surface_created(handle, generation, std::sync::Arc::new(window)),
        None => engine::command(handle, |_| {
            use crate::protocol::{ApiError, ErrorCode};
            Err(ApiError::new(ErrorCode::SurfaceLost, "화면 창을 얻을 수 없습니다"))
        }),
    }
    Ok(())
}

fn native_on_surface_changed(
    _: &mut Env,
    _: JObject,
    handle: jlong,
    generation: jlong,
    width: jint,
    height: jint,
    density: jfloat,
) -> R<()> {
    engine::surface_changed(handle, generation, width, height, density);
    Ok(())
}

fn native_on_surface_destroyed(_: &mut Env, _: JObject, handle: jlong, generation: jlong) -> R<()> {
    engine::surface_destroyed(handle, generation);
    Ok(())
}

fn native_render_frame(_: &mut Env, _: JObject, handle: jlong, generation: jlong, time_ns: jlong) -> R<()> {
    engine::render_frame(handle, generation, time_ns);
    Ok(())
}

fn native_on_touch_event(env: &mut Env, _: JObject, handle: jlong, event: JString) -> R<()> {
    engine::touch(handle, event.try_to_string(env)?);
    Ok(())
}

fn native_set_tool(env: &mut Env, _: JObject, handle: jlong, tool: JString) -> R<()> {
    let tool = tool.try_to_string(env)?;
    engine::command(handle, move |s| s.set_tool(&tool));
    Ok(())
}

fn native_submit_dimension<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    field: JString<'l>,
    value: JString<'l>,
) -> R<JString<'l>> {
    let (field, value) = (field.try_to_string(env)?, value.try_to_string(env)?);
    let response = engine::request(handle, move |s| s.submit_dimension(&field, &value).map(|()| engine::changed(true)));
    env.new_string(response)
}

fn native_toggle_snap(env: &mut Env, _: JObject, handle: jlong, kind: JString, enabled: jboolean) -> R<()> {
    let kind = kind.try_to_string(env)?;
    engine::command(handle, move |s| s.toggle_snap(&kind, enabled));
    Ok(())
}

fn native_undo(_: &mut Env, _: JObject, handle: jlong) -> R<()> {
    engine::command(handle, |s| s.undo());
    Ok(())
}

fn native_redo(_: &mut Env, _: JObject, handle: jlong) -> R<()> {
    engine::command(handle, |s| s.redo());
    Ok(())
}

fn native_set_view_mode(env: &mut Env, _: JObject, handle: jlong, mode: JString) -> R<()> {
    let mode = mode.try_to_string(env)?;
    engine::command(handle, move |s| s.set_view_mode(&mode));
    Ok(())
}

fn native_import_dxf<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong, data: JByteArray<'l>) -> R<JString<'l>> {
    let data = env.convert_byte_array(&data)?;
    env.new_string(engine::request(handle, move |s| s.import_dxf(&data).map(|()| engine::changed(true))))
}

fn native_import_dwg<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong, data: JByteArray<'l>) -> R<JString<'l>> {
    let data = env.convert_byte_array(&data)?;
    env.new_string(engine::request(handle, move |s| s.import_dwg(&data).map(|()| engine::changed(true))))
}

fn native_import_document<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    data: JByteArray<'l>,
) -> R<JString<'l>> {
    let data = env.convert_byte_array(&data)?;
    env.new_string(engine::request(handle, move |s| s.import_document(&data).map(|()| engine::changed(true))))
}

fn bytes<'l>(env: &mut Env<'l>, data: Option<Vec<u8>>) -> R<JByteArray<'l>> {
    match data {
        Some(d) => env.byte_array_from_slice(&d),
        None => Ok(JByteArray::default()),
    }
}

fn native_export_dxf<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JByteArray<'l>> {
    bytes(env, engine::export(handle, |s| s.export_dxf()))
}

fn native_export_stl<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JByteArray<'l>> {
    bytes(env, engine::export(handle, |s| s.export_stl()))
}

fn native_export_pdf<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JByteArray<'l>> {
    bytes(env, engine::export(handle, |s| s.export_pdf()))
}

fn native_export_pdf_with_options<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    options_json: JString<'l>,
) -> R<JByteArray<'l>> {
    let options = options_json.try_to_string(env)?;
    bytes(env, engine::export(handle, move |s| s.export_pdf_with_options(&options)))
}

fn native_execute_action<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    action_json: JString<'l>,
) -> R<JString<'l>> {
    let action = action_json.try_to_string(env)?;
    env.new_string(engine::request(handle, move |s| s.execute_action(&action).map(engine::changed)))
}

fn native_export_document<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JByteArray<'l>> {
    bytes(env, engine::export(handle, |s| s.export_document()))
}

fn native_get_hud_state_json<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JString<'l>> {
    env.new_string(engine::hud_json(handle))
}

fn native_get_layers_json<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JString<'l>> {
    env.new_string(engine::layers_json(handle))
}

fn native_toggle_layer<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    layer: jlong,
    property: JString<'l>,
    enabled: jboolean,
) -> R<JString<'l>> {
    let property = property.try_to_string(env)?;
    let response = engine::request(handle, move |s| s.toggle_layer(layer, &property, enabled).map(engine::changed));
    env.new_string(response)
}

fn native_submit_text<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    content: JString<'l>,
    height_mm: jdouble,
    rotation_deg: jdouble,
) -> R<JString<'l>> {
    let content = content.try_to_string(env)?;
    let response = engine::request(handle, move |s| {
        s.submit_text(&content, height_mm, rotation_deg).map(|()| engine::changed(true))
    });
    env.new_string(response)
}

fn native_add_layer<'l>(
    env: &mut Env<'l>,
    _: JObject<'l>,
    handle: jlong,
    name: JString<'l>,
    color_hex: JString<'l>,
) -> R<JString<'l>> {
    let (name, color) = (name.try_to_string(env)?, color_hex.try_to_string(env)?);
    env.new_string(engine::request(handle, move |s| s.add_layer(&name, &color).map(engine::changed)))
}

fn native_delete_layer<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong, layer: jlong) -> R<JString<'l>> {
    env.new_string(engine::request(handle, move |s| s.delete_layer(layer).map(engine::changed)))
}

fn native_set_grid_step<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong, step_mm: jdouble) -> R<JString<'l>> {
    env.new_string(engine::request(handle, move |s| s.set_grid_step(step_mm).map(engine::changed)))
}

#[cfg(test)]
mod tests {
    /// 계약 v1.5의 메서드 수. 하나라도 빠지면 Kotlin 선언이 호출 시점에야 실패한다.
    #[test]
    fn registers_every_contract_method() {
        assert_eq!(super::METHODS.len(), 29);
    }
}
