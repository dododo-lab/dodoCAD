package com.dodocad.app

import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.CadPointer
import com.dodocad.app.bridge.CadTextPrompt
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.CadTouchEvent
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.bridge.PdfDraftSize
import com.dodocad.app.bridge.PdfRegion
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.ui.components.guide
import com.dodocad.app.ui.components.zoomText
import com.dodocad.app.viewmodel.ToolTab
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CadJsonTest {
    /** 요청서의 HUD 예시를 그대로 읽는다. 확장 키가 없어도 동작해야 한다. */
    @Test
    fun parsesContractHudExample() {
        val hud = CadJson.hud(
            """{"version":1,"ok":true,"revision":42,"data":{"mode":"2d","tool":"line","unit":"mm",
            "cursor":{"x":60,"y":25,"xPx":810,"yPx":230},"snap":{"kind":"center","entityId":8},
            "enabledSnaps":["center","endpoint"],"selection":[],"dimension":{"field":"length","value":"70"},
            "heightMm":18,"canUndo":true,"canRedo":false,"dirty":true,"haptic":{"id":17,"kind":"snap"},
            "lastError":null},"warnings":[],"error":null}""",
        )!!
        assertEquals(42L, hud.revision)
        assertEquals(CadTool.Line, hud.tool)
        assertEquals(SnapKind.Center, hud.snap)
        assertEquals(60.0, hud.cursor!!.x, 0.0)
        assertEquals("70", hud.dimensionValue)
        assertEquals(17L, hud.haptic!!.id)
        assertNull(hud.lastError)
        assertNull(hud.badge)
        // v1.0 응답에 없는 키는 기본값으로 읽는다.
        assertEquals(10.0, hud.gridStepMm, 0.0)
        assertNull(hud.textPrompt)
        assertNull(hud.pdfRegion)
        assertNull(hud.pdfDraftSize)
        assertEquals(0.0, hud.zoomPxPerMm, 0.0)
        assertEquals(0, hud.entityCount)
    }

    @Test
    fun parsesPdfRegionAndDraft() {
        val base = """"selection":[],"dimension":null"""
        val region = """{"minX":-60,"minY":-40,"maxX":60,"maxY":40,"widthMm":120,"heightMm":80}"""
        val confirmed = hud("pdfArea", """$base,"pending":true,"pdfRegion":$region,"pdfDraftSize":null""")
        assertTrue(confirmed.capturingPdf && confirmed.pending)
        assertEquals(PdfRegion(-60.0, -40.0, 60.0, 40.0, 120.0, 80.0), confirmed.pdfRegion)
        assertNull(confirmed.pdfDraftSize)
        val dragging = hud("pdfArea", """$base,"pdfRegion":null,"pdfDraftSize":{"widthMm":3.5,"heightMm":0}""")
        assertNull(dragging.pdfRegion)
        assertEquals(PdfDraftSize(3.5, 0.0), dragging.pdfDraftSize)
        assertFalse(hud("select", base).capturingPdf)
    }

    private fun hud(tool: String, extra: String) = CadJson.hud(
        """{"version":1,"ok":true,"revision":7,"data":{"mode":"2d","tool":"$tool","unit":"mm","cursor":null,
        "snap":null,"enabledSnaps":[],"heightMm":18,"canUndo":false,"canRedo":false,"dirty":false,"haptic":null,
        "lastError":null,$extra},"warnings":[],"error":null}""",
    )!!

    @Test
    fun parsesGridStepAndTextPrompt() {
        val prompt = hud(
            "text",
            """"selection":[],"dimension":null,"pending":true,"gridStepMm":25.0,
            "textPrompt":{"x":12.5,"y":-8.0,"defaultHeightMm":5.0}""",
        )
        assertEquals(CadTool.Text, prompt.tool)
        assertEquals(25.0, prompt.gridStepMm, 0.0)
        assertEquals(CadTextPrompt(12.5, -8.0, 5.0), prompt.textPrompt)
        assertNull(prompt.guide)
        val empty = hud("text", """"selection":[],"dimension":null,"gridStepMm":1,"textPrompt":null""")
        assertNull(empty.textPrompt)
        assertEquals(R.string.guide_text, empty.guide)
    }

    /** 배율·대칭은 형상 선택부터 차례로 안내한다. */
    @Test
    fun guidesTransformSteps() {
        fun guide(tool: String, selection: String, pending: Boolean) =
            hud(tool, """"selection":[$selection],"dimension":null,"pending":$pending""").guide
        assertEquals(R.string.guide_select, guide("scale", "", false))
        assertEquals(R.string.guide_scale_base, guide("scale", "3", false))
        assertEquals(R.string.guide_scale_value, guide("scale", "3", true))
        assertEquals(R.string.guide_select, guide("mirror", "", false))
        assertEquals(R.string.guide_mirror_first, guide("mirror", "3", false))
        assertEquals(R.string.guide_mirror_second, guide("mirror", "3", true))
        val dragging = hud("scale", """"selection":[3],"dimension":{"field":"scale","value":"1.500"},"pending":true""")
        assertTrue(dragging.awaitingScale)
        assertEquals("1.500", dragging.dimensionValue)
    }

    /** 네이티브의 재배정 규칙과 같다: 활성 → 기본 → 첫 레이어, 마지막은 삭제 불가. */
    @Test
    fun deletionTargetFollowsNativeRule() {
        fun layer(id: Long) = LayerInfo(id, "L$id", 0, visible = true, locked = false)
        val state = LayerState(activeId = 5, layers = listOf(layer(4), layer(1), layer(5)))
        assertEquals(5L, state.deletionTarget(4)?.id)
        assertEquals(1L, state.deletionTarget(5)?.id)
        assertEquals(4L, LayerState(5, listOf(layer(4), layer(5))).deletionTarget(5)?.id)
        assertNull(LayerState(1, listOf(layer(1))).deletionTarget(1))
    }

    @Test
    fun newToolsAreInTheirTabs() {
        assertEquals(CadTool.Text, ToolTab.Draw.tools.last())
        val edit = ToolTab.Edit.tools
        val rotate = edit.indexOf(CadTool.Rotate)
        assertEquals(listOf(CadTool.Scale, CadTool.Mirror), edit.subList(rotate + 1, rotate + 3))
        for (tool in CadTool.entries) assertEquals(tool, CadTool.of(tool.id))
        assertEquals(24, CadTool.entries.size)
        assertTrue("영역 지정은 파일 메뉴에만 있다", ToolTab.entries.none { CadTool.PdfArea in it.tools })
    }

    @Test
    fun parsesLayersAndErrors() {
        val layers = CadJson.layers(
            """{"version":1,"ok":true,"revision":42,"data":{"activeId":1,"layers":[{"id":1,"name":"외곽",
            "color":"#DCEAFA","visible":true,"locked":false}]},"warnings":[],"error":null}""",
        )!!
        assertEquals(1L, layers.activeId)
        assertEquals(0xFFDCEAFA, layers.layers.single().color)

        val failure = CadJson.response(
            """{"version":1,"ok":false,"revision":43,"data":null,"warnings":[],
            "error":{"code":"INVALID_DIMENSION","message":"길이는 양수여야 합니다","field":"length"}}""",
        )
        assertFalse(failure.ok)
        assertEquals("length", failure.error!!.field)
    }

    @Test
    fun malformedOrNewerResponsesBecomeFailures() {
        assertFalse(CadJson.response("{").ok)
        assertFalse(CadJson.response("""{"version":2,"ok":true,"revision":1,"data":{},"warnings":[],"error":null}""").ok)
        assertNull(CadJson.hud("""{"version":1,"ok":true,"revision":1,"data":{},"warnings":[],"error":null}"""))
    }

    @Test
    fun writesTouchEventSchema() {
        val event = CadTouchEvent("move", -1, 182_000_000, listOf(CadPointer(2, "stylus", 424.5f, Float.NaN, 0.62f)))
        val json = JSONObject(event.toJson())
        assertEquals(1, json.getInt("version"))
        assertEquals("move", json.getString("action"))
        assertEquals(-1, json.getInt("changedId"))
        assertEquals(182_000_000L, json.getLong("timeNs"))
        val pointer = json.getJSONArray("pointers").getJSONObject(0)
        assertEquals("stylus", pointer.getString("tool"))
        assertEquals(424.5, pointer.getDouble("xPx"), 0.0)
        assertTrue(pointer.getDouble("yPx") == 0.0)
        // 확장이 없는 이벤트는 v1 형식 그대로다.
        assertFalse(json.has("scrollY"))
        assertFalse(json.has("buttonState"))
    }

    @Test
    fun writesPeripheralFieldsOnlyWhenUsed() {
        val mouse = listOf(CadPointer(0, "mouse", 224.5f, 170f, 0f))
        val scroll = JSONObject(CadTouchEvent(CadTouchEvent.SCROLL, -1, 123_000_000, mouse, scrollY = -0.25f).toJson())
        assertEquals("scroll", scroll.getString("action"))
        assertEquals(-0.25, scroll.getDouble("scrollY"), 0.0)
        val drag = JSONObject(CadTouchEvent("move", -1, 1, mouse, buttonState = 0x20).toJson())
        assertEquals(32, drag.getInt("buttonState"))
        assertFalse(drag.has("scrollY"))
        // 최상위 비트도 부호 없는 정수로 보낸다.
        val high = JSONObject(CadTouchEvent("move", -1, 1, mouse, buttonState = Int.MIN_VALUE).toJson())
        assertEquals(2_147_483_648L, high.getLong("buttonState"))
    }

    @Test
    fun parsesZoomAndEntityCount() {
        val hud = hud("select", """"selection":[4,9],"dimension":null,"zoomPxPerMm":2.375,"entityCount":57""")
        assertEquals(2.375, hud.zoomPxPerMm, 0.0)
        assertEquals("선택 수와 전체 수는 다르다", 2 to 57, hud.selection.size to hud.entityCount)
        val whole = hud("select", """"selection":[],"dimension":null,"zoomPxPerMm":4,"entityCount":${Int.MAX_VALUE}""")
        assertEquals(4.0, whole.zoomPxPerMm, 0.0)
        assertEquals(Int.MAX_VALUE, whole.entityCount)
    }

    /** 확장 필드가 잘못돼도 그 값만 기본값이 되고 HUD의 나머지는 살아 있다. */
    @Test
    fun badExtensionFieldsFallBackAlone() {
        for (bad in listOf("null", "\"3\"", "true", "{}", "[1]", "-1", "1e999", "-0.5")) {
            val hud = hud("line", """"selection":[4],"dimension":null,"zoomPxPerMm":$bad,"entityCount":$bad""")
            assertEquals(bad, 0.0, hud.zoomPxPerMm, 0.0)
            assertEquals(bad, 0, hud.entityCount)
            assertEquals(CadTool.Line to listOf(4L), hud.tool to hud.selection)
        }
        for (bad in listOf("2.5", "2147483648", "9223372036854775807", "1e30")) {
            assertEquals(bad, 0, hud("line", """"selection":[],"dimension":null,"entityCount":$bad""").entityCount)
        }
    }

    @Test
    fun zoomIsShortAndHiddenWhenUnknown() {
        assertEquals(
            listOf("2.4", "0.1", "<0.1", "<0.1", "100000.0"),
            listOf(2.375, 0.05, 0.049, 1e-4, 1e5).map(Double::zoomText),
        )
        for (bad in listOf(0.0, -1.0, Double.NaN, Double.POSITIVE_INFINITY)) assertNull(bad.zoomText())
    }
}
