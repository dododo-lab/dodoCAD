package com.dodocad.app

import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.EntityDetails
import com.dodocad.app.bridge.EntityKind
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.bridge.SelectionBounds
import com.dodocad.app.bridge.SelectionSummary
import com.dodocad.app.bridge.ViewPreset
import com.dodocad.app.ui.layout.WindowLayout
import com.dodocad.app.viewmodel.ArrayCheck
import com.dodocad.app.viewmodel.ArrayDraft
import com.dodocad.app.viewmodel.ArrayField
import com.dodocad.app.viewmodel.ArrayRequest
import com.dodocad.app.viewmodel.CadActions
import com.dodocad.app.viewmodel.CadPanel
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.LayerDialog
import com.dodocad.app.viewmodel.NativeStateReader
import com.dodocad.app.viewmodel.PropertyDraft
import com.dodocad.app.viewmodel.PropertyField
import com.dodocad.app.viewmodel.RebuildResult
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PropertiesActionTest {
    private val line = EntityDetails.Line(7, 80.123456789, 30.0)
    private val text = EntityDetails.Text(9, "가", 5.0, 0.0)
    private val bounds = SelectionBounds(-10.0, 0.0, 30.000000123, 20.0, 40.000000123, 20.0)

    private val JSONObject.names: Set<String> get() = keys().asSequence().toSet()

    /** 네이티브는 키가 하나라도 다르면 거절하므로 이름과 형식을 모두 고정한다. */
    @Test
    fun requestsUseExactKeys() {
        assertEquals("""{"action":"selectAll"}""", CadActions.selectAll())
        assertEquals("""{"action":"clearSelection"}""", CadActions.clearSelection())
        val layer = JSONObject(CadActions.setEntityLayer(2))
        assertEquals(setOf("action", "layerId"), layer.names)
        assertEquals("setEntityLayer" to 2, layer.getString("action") to layer.get("layerId"))
        val construction = JSONObject(CadActions.setEntityConstruction(false))
        assertEquals(setOf("action", "construction"), construction.names)
        assertEquals(false, construction.get("construction"))
        val rect = JSONObject(CadActions.rectangularArray(2, 3, 20.5, -20.0))
        assertEquals(setOf("action", "rows", "cols", "dx", "dy"), rect.names)
        assertEquals(listOf<Any>(2, 3), listOf(rect.get("rows"), rect.get("cols")))
        assertEquals(20.5 to -20.0, rect.getDouble("dx") to rect.getDouble("dy"))
        val polar = JSONObject(CadActions.polarArray(1.0, 2.0, 6, -360.0, false))
        assertEquals(setOf("action", "cx", "cy", "count", "angleDeg", "rotateItems"), polar.names)
        assertEquals(listOf<Any>(6, false), listOf(polar.get("count"), polar.get("rotateItems")))
    }

    /** v0.10에서 더한 일곱 요청. */
    @Test
    fun newRequestsUseExactKeys() {
        assertEquals("""{"action":"join"}""", CadActions.join())
        assertEquals("""{"action":"explode"}""", CadActions.explode())
        fun values(text: String) = JSONObject(text).run { names.associateWith(::get) }
        assertEquals(
            mapOf<String, Any>("action" to "updateEntity", "id" to 42, "kind" to "polyline", "closed" to true),
            values(CadActions.setPolylineClosed(42, true)),
        )
        assertEquals(
            mapOf<String, Any>(
                "action" to "updateLayer", "layerId" to 2, "name" to "가공 \"선\"", "colorHex" to "#71CEFF",
                "lineType" to "hidden", "extrudable" to false,
            ),
            values(CadActions.updateLayer(2, "가공 \"선\"", "#71CEFF", LayerLineType.Hidden, false)),
        )
        assertEquals(mapOf<String, Any>("action" to "setGridVisible", "visible" to false), values(CadActions.setGridVisible(false)))
        assertEquals(
            listOf("iso", "top", "front", "right"),
            ViewPreset.entries.map { values(CadActions.setView3D(it)).also { v -> assertEquals("setView3D", v["action"]) }["preset"] },
        )
        val arc = PropertyDraft(EntityDetails.Arc(41, 12.5, 90.123456789, 19.6, 295.0))
        assertEquals(listOf(PropertyField.Radius, PropertyField.StartAngle, PropertyField.SweepAngle), arc.fields)
        val json = JSONObject(arc.type(PropertyField.StartAngle, "25").request()!!)
        assertEquals(setOf("action", "id", "kind", "radiusMm", "startDeg", "sweepDeg"), json.names)
        assertEquals(listOf(12.5, 25.0, 90.123456789), listOf("radiusMm", "startDeg", "sweepDeg").map(json::getDouble))
    }

    /** 회전각은 음수를 받지만 0과 한 바퀴는 받지 않는다. */
    @Test
    fun arcSweepRange() {
        val arc = PropertyDraft(EntityDetails.Arc(1, 10.0, 90.0, 15.7, 0.0))
        for (ok in listOf("-90", "−90", "359.99", "-359.99", "0.5")) {
            assertNotNull(ok, arc.type(PropertyField.SweepAngle, ok).request())
        }
        for (bad in listOf("0", "-0", "360", "-360", "720", "", "-")) {
            val next = arc.type(PropertyField.SweepAngle, bad)
            assertTrue(bad, next.invalid(PropertyField.SweepAngle) && next.request() == null)
        }
        for (start in listOf("-30", "720")) assertNotNull(arc.type(PropertyField.StartAngle, start).request())
        for (radius in listOf("0", "-1")) assertNull(arc.type(PropertyField.Radius, radius).request())
    }

    @Test
    fun rebuildResultCountsFromHuds() {
        fun hud(selected: Int, total: Int) = HudState(selection = List(selected) { it + 1L }, entityCount = total)
        // 여섯을 둘로 잇고, 하나는 그대로 남았다.
        assertEquals(RebuildResult(6, 2, 1), RebuildResult.of(hud(7, 20), hud(2, 16)))
        // 사각형 하나를 넷으로 나누고, 원 하나는 그대로 남았다.
        assertEquals(RebuildResult(1, 4, 1), RebuildResult.of(hud(2, 2), hud(4, 5)))
    }

    /** 레이어 창은 대상이 있는 동안만 이어지고, 프로세스를 다시 만들어도 읽을 수 있다. */
    @Test
    fun layerDialogFollowsItsTarget() {
        fun layer(id: Long, editable: Boolean = true) = LayerInfo(id, "L$id", 0, visible = true, locked = false, editable = editable)
        fun state(vararg layers: LayerInfo) = LayerState(1, layers.toList())
        fun CadUiState.layers(next: LayerState) = receive(NativeStateReader.Change(null, next))
        val dialogs = listOf(LayerDialog.None, LayerDialog.Add, LayerDialog.Edit(2), LayerDialog.Delete(2))
        for (dialog in dialogs) {
            assertEquals(dialog, LayerDialog.restore(dialog.save()))
            val open = CadUiState().withLayerDialog(dialog).copy(layerError = CadError("X", "이유", "name"))
            assertEquals(dialog != LayerDialog.None, open.modalOpen)
            val same = open.layers(state(layer(1), layer(2)))
            assertEquals(dialog to open.layerError, same.layerDialog to same.layerError)
            assertEquals("HUD만 바뀌면 그대로다", dialog, open.receive(NativeStateReader.Change(HudState(), null)).layerDialog)
            val gone = open.layers(state(layer(1)))
            val targeted = dialog is LayerDialog.Edit || dialog is LayerDialog.Delete
            assertEquals(if (targeted) LayerDialog.None else dialog, gone.layerDialog)
            if (targeted) assertNull(gone.layerError)
        }
        assertFalse("마지막 레이어는 지울 수 없다", LayerDialog.Delete(2).fits(state(layer(2))))
        assertFalse("속성을 모르면 덮어쓰지 않는다", LayerDialog.Edit(2).fits(state(layer(2, editable = false))))
        for (bad in listOf(null, "", "edit", "edit:", "edit:x", "move:2")) assertEquals(LayerDialog.None, LayerDialog.restore(bad))
    }

    @Test
    fun updateSendsEveryEditableFieldOfItsKind() {
        val base = setOf("action", "id", "kind")
        val cases = listOf(
            PropertyDraft(line).type(PropertyField.Angle, "45") to setOf("lengthMm", "angleDeg"),
            PropertyDraft(EntityDetails.Circle(1, 5.0, 31.4, 78.5)).type(PropertyField.Radius, "6") to setOf("radiusMm"),
            PropertyDraft(EntityDetails.Rectangle(1, 8.0, 4.0, 0.0, 32.0)).type(PropertyField.Width, "9") to
                setOf("widthMm", "heightMm", "rotationDeg"),
            PropertyDraft(text).type(PropertyField.Height, "6") to setOf("content", "heightMm", "rotationDeg"),
        )
        for ((draft, fields) in cases) {
            val json = JSONObject(draft.request()!!)
            assertEquals(base + fields, json.names)
            assertEquals("updateEntity" to draft.entity.kind.id, json.getString("action") to json.getString("kind"))
            assertEquals(draft.entity.id, json.getLong("id"))
        }
        // 고치지 않은 항목은 화면의 반올림한 글자가 아니라 원래 값을 보낸다.
        val json = JSONObject(cases.first().first.request()!!)
        assertEquals("80.123457", PropertyDraft(line).text(PropertyField.Length))
        assertEquals(80.123456789 to 45.0, json.getDouble("lengthMm") to json.getDouble("angleDeg"))
        for (readOnly in listOf(
            EntityDetails.Arc(1, 1.0, 1.0, 1.0),
            EntityDetails.Polyline(1, 2, false, 1.0, null),
            EntityDetails.Dimension(1, "linear", "5"),
        )) {
            val draft = PropertyDraft(readOnly)
            assertTrue(draft.fields.isEmpty() && draft.request() == null)
        }
    }

    @Test
    fun multilineTextIsEscaped() {
        val content = "첫째 줄\n둘째 \"줄\"\\끝\t"
        val request = PropertyDraft(text).type(PropertyField.Content, content).request()!!
        assertFalse("줄바꿈은 이스케이프한다", request.contains('\n'))
        assertEquals(content, JSONObject(request).getString("content"))
    }

    @Test
    fun draftKnowsWhatChangedAndWhatIsWrong() {
        val draft = PropertyDraft(line)
        assertFalse(draft.dirty)
        assertNull(draft.request())
        val typed = draft.type(PropertyField.Length, "90")
        assertTrue(typed.dirty && typed.valid)
        for (same in listOf("80.123457", "80,123457", " 80.1234570 ")) {
            assertFalse(same, typed.type(PropertyField.Length, same).dirty)
        }
        for (bad in listOf("", "-", "0", "-5", "abc", "1.2.3", "NaN", "Infinity")) {
            val next = draft.type(PropertyField.Length, bad)
            assertTrue(bad, next.dirty && next.invalid(PropertyField.Length) && !next.invalid(PropertyField.Angle))
            assertNull(bad, next.request())
            assertEquals("고칠 수 있게 남긴다", bad, next.text(PropertyField.Length))
        }
        for (angle in listOf("0", "-30", "−30", "720")) assertNotNull(draft.type(PropertyField.Angle, angle).request())
        for (blank in listOf("", " \n ")) assertNull(PropertyDraft(text).type(PropertyField.Content, blank).request())
    }

    private fun summary(entity: EntityDetails?, count: Int = 1) =
        SelectionSummary(count, mapOf(EntityKind.Line to count), bounds, 1, false, entity)

    /** 초안은 같은 객체의 같은 값에서만 이어지고, 거부된 이유와 함께 남는다. */
    @Test
    fun stateKeepsDraftOnlyForTheSameEntity() {
        fun CadUiState.hud(summary: SelectionSummary?, solid: Boolean = false) = receive(
            NativeStateReader.Change(HudState(solid = solid, selectionSummary = summary), null),
        )
        assertNull(CadUiState().editProperty(PropertyField.Length, "3").propertyDraft)
        val editing = CadUiState().on(WindowLayout.Phone).show(CadPanel.Properties)
            .hud(summary(line)).editProperty(PropertyField.Length, "90")
        assertTrue(editing.draftDirty)
        val refused = editing.copy(propertyError = CadError("INVALID_DIMENSION", "이유", "lengthMm"))
        val same = refused.hud(summary(line))
        assertTrue(same.draftDirty && same.propertyError != null && same.panel == CadPanel.Properties)
        assertNull("고치면 이전 이유를 지운다", same.editProperty(PropertyField.Length, "91").propertyError)
        for (other in listOf(summary(line.copy(lengthMm = 90.0)), summary(line.copy(id = 8)), summary(null, 2), null)) {
            val next = refused.hud(other)
            assertNull(next.propertyDraft)
            assertNull(next.propertyError)
        }
        assertFalse(editing.copy(confirmingDraft = true).discardDraft().run { draftDirty || confirmingDraft })
    }

    @Test
    fun solidViewLeavesPropertiesAndArray() {
        val solid = NativeStateReader.Change(HudState(solid = true, selectionSummary = summary(line)), null)
        val phone = CadUiState().on(WindowLayout.Phone).show(CadPanel.Properties).receive(solid)
        assertEquals(CadPanel.None to CadPanel.Layers, phone.panel to phone.lastPanel)
        val tablet = CadUiState().on(WindowLayout.ExpandedTablet).show(CadPanel.Properties).receive(solid)
        assertEquals(CadPanel.Layers, tablet.panel)
        val cleared = NativeStateReader.Change(HudState(), null)
        assertFalse(CadUiState(arrayOpen = true).receive(cleared).arrayOpen)
        assertTrue(CadUiState(arrayOpen = true).receive(solid).arrayOpen)
    }

    private fun ArrayDraft.ready(selected: Int = 1) = check(selected, bounds) as ArrayCheck.Ready
    private fun ArrayDraft.invalid(selected: Int = 1) = check(selected, bounds) as ArrayCheck.Invalid

    @Test
    fun arrayDefaultsAndCounts() {
        val draft = ArrayDraft()
        assertEquals(ArrayCheck.Ready(ArrayRequest.Rectangular(2, 3, 20.0, 20.0), total = 6, added = 5), draft.ready())
        assertEquals(12 to 10, draft.ready(2).run { total to added })
        val polar = draft.copy(polar = true)
        // 고치지 않은 중심은 반올림하지 않은 경계 중심이다.
        assertEquals(ArrayRequest.Polar(bounds.centerX, 10.0, 6, 360.0, true), polar.ready().request)
        assertEquals("10", polar.text(ArrayField.Cx, bounds))
        // 탭을 오가도 두 탭의 입력이 남고, 보이는 탭만 검사한다.
        val both = draft.type(ArrayField.Rows, "x").copy(polar = true).type(ArrayField.Count, "4")
        assertEquals(4, both.ready().total)
        assertEquals(ArrayField.Rows, both.copy(polar = false).invalid().field)
        assertEquals(both, ArrayDraft.restore(both.save()))
    }

    @Test
    fun arrayLimitCountsAddedEntities() {
        val row = ArrayDraft().type(ArrayField.Rows, "1")
        assertEquals(500, row.type(ArrayField.Cols, "501").ready().added)
        assertEquals(500, row.type(ArrayField.Cols, "251").ready(2).added)
        val polar = ArrayDraft(polar = true)
        assertEquals(500, polar.type(ArrayField.Count, "501").ready().added)
        val huge = "9".repeat(40)
        for (check in listOf(
            row.type(ArrayField.Cols, "502").invalid(),
            row.type(ArrayField.Cols, "252").invalid(2),
            row.type(ArrayField.Rows, huge).type(ArrayField.Cols, huge).invalid(),
            polar.type(ArrayField.Count, "502").invalid(),
            polar.type(ArrayField.Count, "2").invalid(501),
        )) {
            assertEquals(ArrayCheck.Invalid(null, R.string.array_limit), check)
        }
    }

    @Test
    fun arrayRejectsBadInput() {
        val rect = ArrayDraft()
        for (bad in listOf("0", "-1", "2.5", "", "x")) {
            assertEquals(ArrayCheck.Invalid(ArrayField.Rows, R.string.array_rows_invalid), rect.type(ArrayField.Rows, bad).invalid())
            assertEquals(ArrayField.Count, rect.copy(polar = true).type(ArrayField.Count, bad).invalid().field)
        }
        val single = rect.type(ArrayField.Rows, "1").type(ArrayField.Cols, "1")
        assertEquals(R.string.array_single, single.invalid().reason)
        assertEquals(ArrayField.Dx, rect.type(ArrayField.Dx, "0").invalid().field)
        assertEquals(ArrayField.Dy, rect.type(ArrayField.Dy, "NaN").invalid().field)
        // 반복하지 않는 축은 0이어도 된다.
        assertEquals(2, rect.type(ArrayField.Rows, "1").type(ArrayField.Dy, "0").ready().added)
        val polar = rect.copy(polar = true)
        for (bad in listOf("0", "360.1", "-361")) {
            assertEquals(R.string.array_angle_invalid, polar.type(ArrayField.Angle, bad).invalid().reason)
        }
        assertNotNull(polar.type(ArrayField.Angle, "-360").ready())
        assertEquals(R.string.array_overlap, polar.copy(rotateItems = false).invalid().reason)
        assertNotNull(polar.copy(rotateItems = false).type(ArrayField.Cx, "50").ready())
    }

    /** 다른 버전이나 손상된 저장 값에서 읽을 수 있는 항목만 살린다. */
    @Test
    fun arrayDraftRestoresOnlyReadableItems() {
        val default = ArrayDraft()
        for (short in listOf(emptyList(), listOf("true"))) assertEquals(default, ArrayDraft.restore(short))
        assertEquals(ArrayDraft(polar = true, rotateItems = false), ArrayDraft.restore(listOf("true", "false")))
        assertEquals(ArrayDraft(rotateItems = false), ArrayDraft.restore(listOf("예", "false")))
        assertEquals(ArrayDraft(polar = true), ArrayDraft.restore(listOf("true", "1")))
        val mixed = listOf<Any?>("true", null, "Rows", "x", "Spacing", "3", "Cx", 7, null, "1", "Count", "", "Dx")
        assertEquals(
            ArrayDraft(polar = true).type(ArrayField.Rows, "x").type(ArrayField.Count, ""),
            ArrayDraft.restore(mixed),
        )
    }
}
