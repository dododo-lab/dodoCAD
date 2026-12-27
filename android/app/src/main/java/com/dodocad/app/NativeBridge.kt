package com.dodocad.app

import android.view.Surface

/**
 * JNI 계약 v1.5의 원형. 이름이나 시그니처를 바꾸면 `crates/dodo-android-bridge/src/jni_api.rs`도 함께 바꿔야 한다.
 * 앱 코드는 이 객체 대신 [com.dodocad.app.bridge.CadNativeBridge]를 사용한다.
 */
object NativeBridge {
    init {
        System.loadLibrary("dodo_android_bridge")
    }

    external fun nativeCreate(density: Float): Long
    external fun nativeDestroy(handle: Long)
    external fun nativeOnSurfaceCreated(handle: Long, surface: Surface, generation: Long)
    external fun nativeOnSurfaceChanged(handle: Long, generation: Long, widthPx: Int, heightPx: Int, density: Float)
    external fun nativeOnSurfaceDestroyed(handle: Long, generation: Long)
    external fun nativeRenderFrame(handle: Long, generation: Long, frameTimeNs: Long)
    external fun nativeOnTouchEvent(handle: Long, eventJson: String)
    external fun nativeSetTool(handle: Long, tool: String)
    external fun nativeSubmitDimension(handle: Long, field: String, value: String): String
    external fun nativeToggleSnap(handle: Long, kind: String, enabled: Boolean)
    external fun nativeUndo(handle: Long)
    external fun nativeRedo(handle: Long)
    external fun nativeSetViewMode(handle: Long, mode: String)
    external fun nativeImportDxf(handle: Long, data: ByteArray): String
    external fun nativeExportDxf(handle: Long): ByteArray?
    external fun nativeExportStl(handle: Long): ByteArray?
    external fun nativeGetHudStateJson(handle: Long): String
    external fun nativeGetLayersJson(handle: Long): String
    external fun nativeToggleLayer(handle: Long, layerId: Long, property: String, enabled: Boolean): String
    external fun nativeExportDocument(handle: Long): ByteArray?
    external fun nativeImportDocument(handle: Long, data: ByteArray): String
    external fun nativeSubmitText(handle: Long, content: String, heightMm: Double, rotationDeg: Double): String
    external fun nativeAddLayer(handle: Long, name: String, colorHex: String): String
    external fun nativeDeleteLayer(handle: Long, layerId: Long): String
    external fun nativeSetGridStep(handle: Long, stepMm: Double): String
    external fun nativeExportPdf(handle: Long): ByteArray?
    external fun nativeImportDwg(handle: Long, data: ByteArray): String
    external fun nativeExportPdfWithOptions(handle: Long, optionsJson: String): ByteArray?
    external fun nativeExecuteAction(handle: Long, actionJson: String): String
}
