package com.dodocad.app

import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.CadPointer
import com.dodocad.app.bridge.CadTextPrompt
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.CadTouchEvent
import com.dodocad.app.bridge.EntityDetails
import com.dodocad.app.bridge.EntityKind
import com.dodocad.app.bridge.JoinBase
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.bridge.PdfDraftSize
import com.dodocad.app.bridge.PdfRegion
import com.dodocad.app.bridge.SelectionBounds
import com.dodocad.app.bridge.SnapKind
import com.dodocad.app.bridge.SolidSummary
import com.dodocad.app.bridge.ViewPreset
import com.dodocad.app.ui.components.guide
import com.dodocad.app.ui.components.guideValue
import com.dodocad.app.ui.components.volumeText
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
        assertNull(hud.selectionSummary)
        assertTrue(hud.showGrid)
        assertNull(hud.solidSummary)
    }

    @Test
    fun presetAndJoinBaseAreOptionalAndStrict() {
        fun read(preset: String, base: String) = hud(
            "select",
            """"selection":[1,2],"dimension":null,"viewPreset":"$preset","selectionSummary":{
            "count":2,"counts":{"line":2},"bounds":{"minX":0,"minY":0,"maxX":1,"maxY":1,"widthMm":1,"heightMm":1},
            "entity":null,"canJoin":true,"joinBase":$base,"joinCount":2,"explodeCount":3}""",
        )
        val valid = read("front", """{"layerName":"외곽","construction":false}""")
        assertEquals(ViewPreset.Front, valid.viewPreset)
        assertEquals(JoinBase("외곽", false), valid.selectionSummary!!.joinBase)
        val bad = read("unknown", """{"layerName":"외곽","construction":"false"}""")
        assertNull(bad.viewPreset)
        assertNull(bad.selectionSummary!!.joinBase)
        assertTrue(bad.selectionSummary.canJoin)
        assertEquals(2, bad.selectionSummary.joinCount)
        assertNull(bad.selectionSummary.explodeCount)
    }

    @Test
    fun parsesGridVisibilityAndSolidSummary() {
        fun read(extra: String) = hud("orbit", """"selection":[],"dimension":null,$extra""")
        val solid = """{"widthMm":10,"depthMm":20,"heightMm":5,"volumeMm3":1000,"triangleCount":12}"""
        val hud = read(""""showGrid":false,"solidSummary":$solid""")
        assertFalse(hud.showGrid)
        assertEquals(SolidSummary(10.0, 20.0, 5.0, 1000.0, 12), hud.solidSummary)
        assertNull(read(""""showGrid":true,"solidSummary":null""").solidSummary)
        for (bad in listOf("3", "{}", "[]", "\"x\"", solid.replace("12", "-1"), solid.replace("1000", "\"1000\""))) {
            val broken = read(""""showGrid":$bad,"solidSummary":$bad""")
            assertTrue(bad, broken.showGrid && broken.solidSummary == null)
            assertEquals(CadTool.Orbit, broken.tool)
        }
    }

    /** 체적은 1,000 mm³부터 cm³로 적고, 작은 양수를 0으로 보이지 않는다. */
    @Test
    fun volumeChoosesItsUnit() {
        fun text(volume: Double) = SolidSummary(1.0, 1.0, 1.0, volume, 12).volumeText()
        assertEquals("999.5 mm³", text(999.5))
        assertEquals("1 cm³", text(1_000.0))
        assertEquals("234.57 cm³", text(234_567.0))
        assertEquals("<0.01 mm³", text(0.001))
    }

    @Test
    fun parsesLayerAttributes() {
        fun layer(extra: String) = CadJson.layers(
            """{"version":1,"ok":true,"revision":1,"data":{"activeId":2,"layers":[{"id":2,"name":"가공선",
            "color":"#71CEFF","visible":true,"locked":false$extra}]},"warnings":[],"error":null}""",
        )!!.layers.single()
        val full = layer(""","lineType":"hidden","extrudable":false,"entityCount":17""")
        assertEquals(
            LayerInfo(2, "가공선", 0xFF71CEFF, true, false, LayerLineType.Hidden, false, 17, editable = true),
            full,
        )
        // 구 응답은 기본값으로 보이되, 모르는 속성을 덮어쓰지 않게 편집을 막는다.
        for (old in listOf("", ""","lineType":"dashed","extrudable":true""", ""","lineType":"center"""")) {
            val info = layer(old)
            assertFalse(old, info.editable)
            assertNull(info.entityCount)
            assertTrue(info.extrudable)
        }
        assertNull(layer(""","entityCount":-1""").entityCount)
        assertEquals(0, layer(""","entityCount":0""").entityCount)
    }

    @Test
    fun parsesRebuildAndCloseFlags() {
        val arc = """{"id":7,"kind":"arc","radiusMm":10,"sweepDeg":90,"arcLengthMm":15.7,"startDeg":295}"""
        assertEquals(EntityDetails.Arc(7, 10.0, 90.0, 15.7, 295.0), summary(arc)!!.entity)
        fun polyline(vertices: Int, extra: String) =
            summary("""{"id":7,"kind":"polyline","vertexCount":$vertices,"closed":false,"lengthMm":20,"areaMm2":null$extra}""")!!
                .entity as EntityDetails.Polyline
        assertTrue(polyline(2, ""","canClose":true""").canClose)
        assertFalse(polyline(3, ""","canClose":false""").canClose)
        assertEquals(listOf(false, true), listOf(2, 3).map { polyline(it, "").canClose })
        val flags = hud(
            "select",
            """"selection":[7],"dimension":null,"selectionSummary":{"count":1,"counts":{"line":1},
            "bounds":{"minX":0,"minY":0,"maxX":1,"maxY":1,"widthMm":1,"heightMm":1},"layerId":1,"construction":false,
            "entity":null,"canJoin":true,"canExplode":"yes"}""",
        ).selectionSummary!!
        assertTrue(flags.canJoin && !flags.canExplode)
        assertFalse(summary("null")!!.run { canJoin || canExplode })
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
        val trim = edit.indexOf(CadTool.Trim)
        assertEquals(listOf(CadTool.Extend, CadTool.Fillet, CadTool.Chamfer, CadTool.Delete), edit.subList(trim + 1, edit.size))
        assertEquals(26, CadTool.entries.size)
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

    private fun summary(entity: String, layer: String = "2", construction: String = "false", counts: String = "{\"line\":1}") =
        hud(
            "select",
            """"selection":[7],"dimension":null,"selectionSummary":{"count":1,"counts":$counts,
            "bounds":{"minX":10,"minY":20,"maxX":90,"maxY":30,"widthMm":80,"heightMm":10},
            "layerId":$layer,"construction":$construction,"entity":$entity}""",
        ).selectionSummary

    /** 계약의 일곱 종류를 필드까지 읽는다. */
    @Test
    fun parsesSelectionSummaryOfEveryKind() {
        val cases = mapOf(
            """"kind":"line","lengthMm":80,"angleDeg":30.5""" to EntityDetails.Line(7, 80.0, 30.5),
            """"kind":"circle","radiusMm":5,"circumferenceMm":31.4,"areaMm2":78.5""" to EntityDetails.Circle(7, 5.0, 31.4, 78.5),
            """"kind":"rectangle","widthMm":8,"heightMm":4,"rotationDeg":-90,"areaMm2":32""" to
                EntityDetails.Rectangle(7, 8.0, 4.0, -90.0, 32.0),
            """"kind":"arc","radiusMm":10,"sweepDeg":180,"arcLengthMm":31.4""" to EntityDetails.Arc(7, 10.0, 180.0, 31.4),
            """"kind":"polyline","vertexCount":3,"closed":false,"lengthMm":20,"areaMm2":null""" to
                EntityDetails.Polyline(7, 3, false, 20.0, null),
            """"kind":"polyline","vertexCount":4,"closed":true,"lengthMm":20,"areaMm2":25""" to
                EntityDetails.Polyline(7, 4, true, 20.0, 25.0),
            """"kind":"text","content":"첫째\n\"둘째\"","heightMm":5,"rotationDeg":0""" to
                EntityDetails.Text(7, "첫째\n\"둘째\"", 5.0, 0.0),
            """"kind":"dimension","dimensionKind":"radius","displayValue":"R7.00"""" to
                EntityDetails.Dimension(7, "radius", "R7.00"),
        )
        for ((json, expected) in cases) {
            val parsed = summary("{\"id\":7,$json}")!!
            assertEquals(expected, parsed.entity)
            assertEquals(expected.kind, parsed.entity?.kind)
        }
        assertEquals(EntityKind.entries.toSet(), cases.values.map { it.kind }.toSet())
        val bounds = summary("null")!!.bounds
        assertEquals(SelectionBounds(10.0, 20.0, 90.0, 30.0, 80.0, 10.0), bounds)
        assertEquals(50.0 to 25.0, bounds.centerX to bounds.centerY)
    }

    /** 혼합(`null`)과 거짓을 구분하고, 레이어와 보조선은 따로 혼합일 수 있다. */
    @Test
    fun mixedSummaryIsNotFalse() {
        val mixed = summary("null", layer = "null", construction = "null", counts = """{"circle":1,"line":2}""")!!
        assertNull(mixed.layerId)
        assertNull(mixed.construction)
        assertNull(mixed.entity)
        assertEquals(listOf(EntityKind.Line to 2, EntityKind.Circle to 1), mixed.counts.toList())
        val half = summary("null", layer = "null", construction = "false")!!
        assertNull(half.layerId)
        assertEquals(false, half.construction)
        assertEquals(2L to true, summary("null", construction = "true")!!.run { layerId to construction })
    }

    @Test
    fun badSummaryIsDroppedAlone() {
        for (bad in listOf("null", "3", "{}", "[]", """{"count":1}""")) {
            val hud = hud("line", """"selection":[4],"dimension":null,"selectionSummary":$bad""")
            assertNull(bad, hud.selectionSummary)
            assertEquals(listOf(4L), hud.selection)
        }
        assertNull("모르는 종류는 치수만 비운다", summary("""{"id":7,"kind":"spline"}""")!!.entity)
        assertNull(summary("""{"id":7,"kind":"line","lengthMm":"80","angleDeg":null}"""))
    }

    @Test
    fun guidesEditTools() {
        fun guide(tool: String, pending: Boolean) = hud(tool, """"selection":[],"dimension":null,"pending":$pending""").guide
        assertEquals(R.string.guide_extend, guide("extend", false))
        assertEquals(R.string.guide_chamfer_first, guide("chamfer", false))
        assertEquals(R.string.guide_chamfer_second, guide("chamfer", true))
        assertEquals(R.string.guide_fillet_first, guide("fillet", false))
        assertEquals(R.string.guide_fillet_second, guide("fillet", true))
    }

    /** 둘째 단계의 안내에는 실제로 적용할 값을 불필요한 0 없이 넣는다. */
    @Test
    fun cornerGuidesShowTheAppliedSize() {
        fun value(tool: String, size: String?, pending: Boolean = true): String? {
            val dimension = size?.let { """{"field":"length","value":"$it"}""" }
            return hud(tool, """"selection":[],"dimension":$dimension,"pending":$pending""").guideValue
        }
        for (tool in listOf("fillet", "chamfer")) {
            val shown = mapOf(null to "5", "5" to "5", "5.00" to "5", "2.50" to "2.5", "20" to "20", "0" to "0", "0.0000001" to "0.0000001", "x" to "5")
            for ((size, text) in shown) assertEquals(text, value(tool, size))
            assertNull(value(tool, "5", pending = false))
        }
        for (tool in listOf("extend", "offset", "scale")) assertNull(tool, value(tool, "5"))
    }

    @Test
    fun navigationMatchesNativeRule() {
        fun event(buttons: Int, vararg tools: String) =
            CadTouchEvent("move", -1, 1, tools.mapIndexed { i, tool -> CadPointer(i, tool, 0f, 0f, 1f) }, buttonState = buttons)
        for (e in listOf(event(0, "finger", "finger"), event(0x02, "mouse"), event(0x20, "stylus"))) assertTrue("$e", e.navigates)
        for (e in listOf(event(0, "finger"), event(0x01, "mouse"), event(0, "stylus", "finger"), event(0x02, "finger"))) {
            assertFalse("$e", e.navigates)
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
