package com.dodocad.app.viewmodel

import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.PdfRegion
import org.json.JSONObject

/**
 * 시스템 저장창을 열기 직전에 고정한 PDF 출력 요청.
 *
 * 저장창에 다녀오는 동안 설정이 바뀌어도 이 값으로 내보내고, 도면이나 선택이 바뀌었으면 내보내지 않는다.
 *
 * @property document 문서 식별자와 이력 위치([HudState.docRevision]).
 */
data class PdfExportRequest(
    val scope: PdfExportScope,
    val orientation: PdfOrientation,
    val showFrame: Boolean,
    val colorMode: PdfColorMode,
    val region: PdfRegion?,
    val selection: List<Long>,
    val document: String,
) {
    /** 저장창에서 돌아온 지금도 요청할 때와 같은 대상을 내보내는지. */
    fun matches(hud: HudState): Boolean =
        hud.docRevision == document && (scope != PdfExportScope.Selection || hud.selection == selection)

    /** 네이티브의 `export_pdf_with_options`가 받는 형식. 도면명은 문서의 이름을 쓰도록 넣지 않는다. */
    fun toJson(): String = JSONObject()
        .put("scope", scope.id)
        .put("orientation", orientation.id)
        .put("showFrame", showFrame)
        .put("colorMode", colorMode.id)
        .apply {
            region?.let {
                val corners = JSONObject().put("minX", it.minX).put("minY", it.minY).put("maxX", it.maxX).put("maxY", it.maxY)
                put("region", corners)
            }
        }
        .toString()

    companion object {
        /** 내보낼 대상이 없으면(빈 선택, 확정 전 영역) `null`. */
        fun of(scope: PdfExportScope, settings: AppSettings, hud: HudState): PdfExportRequest? {
            val ready = when (scope) {
                PdfExportScope.All -> true
                PdfExportScope.Region -> hud.pdfRegion != null
                PdfExportScope.Selection -> hud.selection.isNotEmpty()
            }
            if (!ready) return null
            return PdfExportRequest(
                scope = scope,
                orientation = settings.pdfOrientation,
                showFrame = settings.pdfShowFrame,
                colorMode = settings.pdfColorMode,
                region = hud.pdfRegion.takeIf { scope == PdfExportScope.Region },
                selection = hud.selection,
                document = hud.docRevision,
            )
        }
    }
}

/** 캡처 막대에서 이번 출력에만 바꾸는 세 값. 저장된 [AppSettings]는 건드리지 않는다. */
data class PdfQuickOptions(
    val orientation: PdfOrientation,
    val showFrame: Boolean,
    val colorMode: PdfColorMode,
) {
    /** 자동 → 가로 → 세로 → 자동. */
    fun nextOrientation(): PdfQuickOptions =
        copy(orientation = PdfOrientation.entries.run { get((orientation.ordinal + 1) % size) })

    fun toggleFrame(): PdfQuickOptions = copy(showFrame = !showFrame)

    fun toggleColor(): PdfQuickOptions = copy(
        colorMode = if (colorMode == PdfColorMode.Color) PdfColorMode.Monochrome else PdfColorMode.Color,
    )

    /** 세 값만 덮어쓴 설정 사본. */
    fun applyTo(settings: AppSettings): AppSettings =
        settings.copy(pdfOrientation = orientation, pdfShowFrame = showFrame, pdfColorMode = colorMode)

    companion object {
        fun of(settings: AppSettings) =
            PdfQuickOptions(settings.pdfOrientation, settings.pdfShowFrame, settings.pdfColorMode)
    }
}

/**
 * 영역 지정을 취소했을 때 되돌릴 도구. 3D 도구를 고르면 네이티브가 보기도 3D로 되돌린다.
 *
 * 선택이 있을 때 삭제 도구를 다시 고르면 곧바로 지워지므로 선택 도구로 대신한다.
 */
fun toolAfterCapture(previous: CadTool, hud: HudState): CadTool =
    if (previous == CadTool.Delete && hud.selection.isNotEmpty()) CadTool.Select else previous
