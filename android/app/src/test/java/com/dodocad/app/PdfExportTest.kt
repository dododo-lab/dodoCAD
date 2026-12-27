package com.dodocad.app

import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.PdfRegion
import com.dodocad.app.ui.components.areaMm
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.NativeStateReader
import com.dodocad.app.viewmodel.PdfColorMode
import com.dodocad.app.viewmodel.PdfExportRequest
import com.dodocad.app.viewmodel.PdfExportScope
import com.dodocad.app.viewmodel.PdfOrientation
import com.dodocad.app.viewmodel.PdfQuickOptions
import com.dodocad.app.viewmodel.toolAfterCapture
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PdfExportTest {
    private val region = PdfRegion(-60.0, -40.0, 60.0, 40.5, 120.0, 80.5)
    private val hud = HudState(docRevision = "2:5", selection = listOf(3, 7), pdfRegion = region)
    private val settings = AppSettings(
        pdfScope = PdfExportScope.Selection,
        pdfOrientation = PdfOrientation.Landscape,
        pdfShowFrame = false,
        pdfColorMode = PdfColorMode.Monochrome,
    )

    /** 네이티브가 요구하는 네 키를 항상 보내고, 영역은 영역 출력에만 넣는다. */
    @Test
    fun writesNativeContract() {
        val json = JSONObject(PdfExportRequest.of(PdfExportScope.Region, settings, hud)!!.toJson())
        assertEquals(setOf("scope", "orientation", "showFrame", "colorMode", "region"), json.keys().asSequence().toSet())
        assertEquals("region", json.getString("scope"))
        assertEquals("landscape", json.getString("orientation"))
        assertEquals(false, json.get("showFrame"))
        assertEquals("monochrome", json.getString("colorMode"))
        val corners = json.getJSONObject("region")
        assertEquals(listOf(-60.0, -40.0, 60.0, 40.5), listOf("minX", "minY", "maxX", "maxY").map(corners::getDouble))
        for (scope in listOf(PdfExportScope.All, PdfExportScope.Selection)) {
            assertFalse(JSONObject(PdfExportRequest.of(scope, settings, hud)!!.toJson()).has("region"))
        }
    }

    @Test
    fun nothingToExportMakesNoRequest() {
        val empty = HudState(docRevision = "2:5")
        assertNull(PdfExportRequest.of(PdfExportScope.Region, settings, empty))
        assertNull(PdfExportRequest.of(PdfExportScope.Selection, settings, empty))
        assertEquals("2:5", PdfExportRequest.of(PdfExportScope.All, settings, empty)!!.document)
    }

    @Test
    fun staleRequestsDoNotMatch() {
        for (scope in PdfExportScope.entries) {
            val request = PdfExportRequest.of(scope, settings, hud)!!
            assertTrue(request.matches(hud.copy(revision = 99)))
            assertFalse(request.matches(hud.copy(docRevision = "2:6")))
            assertFalse(request.matches(hud.copy(docRevision = "3:5")))
            assertEquals(scope != PdfExportScope.Selection, request.matches(hud.copy(selection = listOf(3))))
        }
    }

    @Test
    fun cancelRestoresThePreviousToolWithoutDeleting() {
        for (tool in listOf(CadTool.Select, CadTool.Line, CadTool.Orbit)) assertEquals(tool, toolAfterCapture(tool, hud))
        assertEquals(CadTool.Select, toolAfterCapture(CadTool.Delete, hud))
        assertEquals(CadTool.Delete, toolAfterCapture(CadTool.Delete, HudState()))
    }

    @Test
    fun areaSizeIsShort() {
        assertEquals(
            listOf("120", "80.5", "0.01", "<0.01", "0", "100", "33.33"),
            listOf(120.0, 80.5, 0.01, 0.0099, 0.0, 100.0, 33.333).map(Double::areaMm),
        )
    }

    private val capturing = hud.copy(tool = CadTool.PdfArea)

    private fun CadUiState.on(next: HudState) = receive(NativeStateReader.Change(next, null))

    private fun CadUiState.change(edit: PdfQuickOptions.() -> PdfQuickOptions) = copy(pdfOptions = pdfOptions?.edit())

    private fun CadUiState.region() = pdfRequest(PdfExportScope.Region)!!.run { Triple(orientation, showFrame, colorMode) }

    /** 칩을 끝까지 돌리면 처음 값으로 돌아오고 다른 값은 그대로다. */
    @Test
    fun quickOptionsCycle() {
        val start = PdfQuickOptions.of(AppSettings())
        assertEquals(PdfQuickOptions(PdfOrientation.Auto, true, PdfColorMode.Color), start)
        val turns = generateSequence(start, PdfQuickOptions::nextOrientation).take(4).toList()
        assertEquals(
            listOf(PdfOrientation.Auto, PdfOrientation.Landscape, PdfOrientation.Portrait, PdfOrientation.Auto),
            turns.map { it.orientation },
        )
        assertEquals(start, turns.last())
        assertEquals(start.copy(showFrame = false), start.toggleFrame())
        assertEquals(start.copy(colorMode = PdfColorMode.Monochrome), start.toggleColor())
        assertEquals(start, start.toggleFrame().toggleFrame().toggleColor().toggleColor())
    }

    /** 기본값이 아닌 설정에서 시작해 이번 영역 출력에만 바뀐다. 다른 범위와 저장된 설정은 그대로다. */
    @Test
    fun quickOptionsOnlyAffectTheRegion() {
        val entered = CadUiState(hud = capturing, settings = settings).beginPdfArea()
        assertEquals(Triple(PdfOrientation.Landscape, false, PdfColorMode.Monochrome), entered.region())
        val changed = entered.change { nextOrientation().toggleFrame().toggleColor() }
        assertEquals(Triple(PdfOrientation.Portrait, true, PdfColorMode.Color), changed.region())
        assertEquals(settings, changed.settings)
        for (scope in listOf(PdfExportScope.All, PdfExportScope.Selection)) {
            assertEquals(PdfExportRequest.of(scope, settings, capturing), changed.pdfRequest(scope))
        }
        // 저장창을 열기 전에 고정한 요청은 뒤에 바꾼 옵션을 따라가지 않는다.
        val fixed = changed.pdfRequest(PdfExportScope.Region)!!
        assertEquals("portrait", JSONObject(fixed.toJson()).getString("orientation"))
        assertEquals("landscape", JSONObject(changed.change { copy(orientation = PdfOrientation.Landscape) }
            .pdfRequest(PdfExportScope.Region)!!.toJson()).getString("orientation"))
        assertEquals(PdfOrientation.Portrait, fixed.orientation)
    }

    /** 다시 지정·저장창 취소·실패는 옵션을 남기고, 취소·저장 성공·문서 교체는 버린다. */
    @Test
    fun quickOptionsLifecycle() {
        // 진입 명령이 아직 처리되지 않아 이전 도구의 HUD가 한 번 더 와도 남는다.
        val chosen = CadUiState(hud = HudState(tool = CadTool.Line), settings = settings).beginPdfArea()
            .change(PdfQuickOptions::toggleColor).on(HudState(revision = 2, tool = CadTool.Line)).on(capturing)
        val options = chosen.pdfOptions!!
        assertEquals(PdfColorMode.Color, options.colorMode)
        // 다시 지정: 영역만 비고 도구는 그대로다. 저장 실패는 오류만 더해진다.
        val retried = chosen.on(capturing.copy(pdfRegion = null))
        assertEquals(options, retried.pdfOptions)
        assertNull(retried.pdfRequest(PdfExportScope.Region))
        assertEquals(options, retried.on(capturing.copy(revision = 9)).pdfOptions)
        // 설정을 바꿔도 진행 중인 임시값은 바뀌지 않는다.
        assertEquals(options, chosen.copy(settings = AppSettings()).pdfOptions)

        assertNull("캡처 취소와 저장 성공", chosen.endPdfArea().pdfOptions)
        assertNull("문서 교체", chosen.on(HudState(docRevision = "3:0")).pdfOptions)
        // 다음 캡처는 저장된 설정에서 다시 시작한다.
        assertEquals(PdfQuickOptions.of(settings), chosen.endPdfArea().beginPdfArea().pdfOptions)
        // 옵션이 없으면 저장된 설정으로 내보낸다.
        assertEquals(PdfExportRequest.of(PdfExportScope.Region, settings, capturing), chosen.endPdfArea().pdfRequest(PdfExportScope.Region))
    }
}
