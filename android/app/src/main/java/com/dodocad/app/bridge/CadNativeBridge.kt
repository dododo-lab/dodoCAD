package com.dodocad.app.bridge

import android.view.Surface
import com.dodocad.app.NativeBridge

/**
 * 네이티브 세션 하나를 소유하는 타입 안전 래퍼.
 *
 * `submit…`, `import…`, `export…`, `…Layer`, `setGridStep`, `executeAction`은 렌더 스레드의 응답을 기다리므로 UI 스레드에서 호출하지 않는다.
 * [surfaceDestroyed]는 계약상 정리가 끝날 때까지 기다려야 하므로 예외다.
 */
class CadNativeBridge private constructor(private val handle: Long) {

    fun close() = NativeBridge.nativeDestroy(handle)

    fun surfaceCreated(surface: Surface, generation: Long) =
        NativeBridge.nativeOnSurfaceCreated(handle, surface, generation)

    fun surfaceChanged(generation: Long, widthPx: Int, heightPx: Int, density: Float) =
        NativeBridge.nativeOnSurfaceChanged(handle, generation, widthPx, heightPx, density)

    fun surfaceDestroyed(generation: Long) = NativeBridge.nativeOnSurfaceDestroyed(handle, generation)

    fun renderFrame(generation: Long, frameTimeNs: Long) =
        NativeBridge.nativeRenderFrame(handle, generation, frameTimeNs)

    fun touch(event: CadTouchEvent) = NativeBridge.nativeOnTouchEvent(handle, event.toJson())

    fun setTool(tool: CadTool) = NativeBridge.nativeSetTool(handle, tool.id)

    fun setSolidMode(solid: Boolean) = NativeBridge.nativeSetViewMode(handle, if (solid) "3d" else "2d")

    /** 상하 도구 막대가 표면 위에 겹치는지 알린다. 맞춤과 루페가 가시 영역을 계산할 때 쓴다. */
    fun setBarsOverlay(overlay: Boolean) =
        NativeBridge.nativeSetViewMode(handle, if (overlay) "barsOverlay" else "barsOutside")

    fun setSnap(kind: SnapKind, enabled: Boolean) = NativeBridge.nativeToggleSnap(handle, kind.id, enabled)

    fun undo() = NativeBridge.nativeUndo(handle)

    fun redo() = NativeBridge.nativeRedo(handle)

    fun hudJson(): String = NativeBridge.nativeGetHudStateJson(handle)

    fun layersJson(): String = NativeBridge.nativeGetLayersJson(handle)

    fun submitDimension(field: DimensionField, value: String): CadResponse =
        CadJson.response(NativeBridge.nativeSubmitDimension(handle, field.id, value))

    fun setLayer(layerId: Long, property: LayerProperty, enabled: Boolean): CadResponse =
        CadJson.response(NativeBridge.nativeToggleLayer(handle, layerId, property.id, enabled))

    fun submitText(content: String, heightMm: Double, rotationDeg: Double): CadResponse =
        CadJson.response(NativeBridge.nativeSubmitText(handle, content, heightMm, rotationDeg))

    fun addLayer(name: String, colorHex: String): CadResponse =
        CadJson.response(NativeBridge.nativeAddLayer(handle, name, colorHex))

    fun deleteLayer(layerId: Long): CadResponse = CadJson.response(NativeBridge.nativeDeleteLayer(handle, layerId))

    fun setGridStep(stepMm: Double): CadResponse = CadJson.response(NativeBridge.nativeSetGridStep(handle, stepMm))

    /** 선택·속성·배열 요청. JSON은 [com.dodocad.app.viewmodel.CadActions]로 만든다. */
    fun executeAction(actionJson: String): CadResponse =
        CadJson.response(NativeBridge.nativeExecuteAction(handle, actionJson))

    fun importDxf(data: ByteArray): CadResponse = CadJson.response(NativeBridge.nativeImportDxf(handle, data))

    fun importDwg(data: ByteArray): CadResponse = CadJson.response(NativeBridge.nativeImportDwg(handle, data))

    fun importDocument(data: ByteArray): CadResponse =
        CadJson.response(NativeBridge.nativeImportDocument(handle, data))

    fun exportDxf(): ByteArray? = NativeBridge.nativeExportDxf(handle)

    fun exportPdf(): ByteArray? = NativeBridge.nativeExportPdf(handle)

    /** 범위·방향·도면틀·색을 정한 PDF. 실패하면 `null`이고 이유는 HUD의 `lastError`에 남는다. */
    fun exportPdfWithOptions(optionsJson: String): ByteArray? =
        NativeBridge.nativeExportPdfWithOptions(handle, optionsJson)

    fun exportStl(): ByteArray? = NativeBridge.nativeExportStl(handle)

    fun exportDocument(): ByteArray? = NativeBridge.nativeExportDocument(handle)

    companion object {
        /** 라이브러리를 읽지 못했거나 세션을 만들지 못하면 `null`. */
        fun create(density: Float): CadNativeBridge? = try {
            NativeBridge.nativeCreate(density).takeIf { it > 0 }?.let(::CadNativeBridge)
        } catch (_: LinkageError) {
            null
        }
    }
}
