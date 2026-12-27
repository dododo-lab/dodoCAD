package com.dodocad.app

import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.LayerInfo
import com.dodocad.app.bridge.LayerState
import com.dodocad.app.viewmodel.CadUiState
import com.dodocad.app.viewmodel.NativeStateReader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class NativeStateReaderTest {
    private var hudParses = 0
    private var layerParses = 0

    /** 숫자만 적은 문자열을 리비전과 활성 레이어로 읽는다. */
    private fun reader() = NativeStateReader(
        { text -> hudParses++; text.toLongOrNull()?.let { HudState(revision = it) } },
        { text -> layerParses++; text.toLongOrNull()?.let { LayerState(activeId = it) } },
    )

    @Test
    fun unchangedTextIsNotParsedAgain() {
        val reader = reader()
        assertEquals(NativeStateReader.Change(HudState(revision = 1), LayerState(activeId = 7)), reader.read("1", "7"))
        repeat(3) { assertNull(reader.read("1", "7")) }
        assertEquals(1 to 1, hudParses to layerParses)
        for (i in 2L..9L) assertNull("커서만 움직이면 레이어는 그대로다", reader.read("$i", "7")!!.layers)
        assertEquals(9 to 1, hudParses to layerParses)
    }

    /** HUD가 그대로여도 레이어 변경을 반영하고, 그 반대에서는 기존 목록을 유지한다. */
    @Test
    fun layersAloneAreApplied() {
        val reader = reader()
        val first = CadUiState().receive(reader.read("1", "7")!!)
        val change = reader.read("1", "8")!!
        assertNull(change.hud)
        val second = first.receive(change)
        assertEquals(8L, second.layers.activeId)
        assertSame(first.hud, second.hud)
        val third = second.receive(reader.read("2", "8")!!)
        assertSame(second.layers, third.layers)
        assertEquals(2L, third.hud.revision)
    }

    @Test
    fun unreadableHalfDoesNotBlockTheOther() {
        val reader = reader()
        assertEquals(NativeStateReader.Change(null, LayerState(activeId = 7)), reader.read("{", "7"))
        assertNull(reader.read("{", "7"))
        assertEquals(NativeStateReader.Change(HudState(revision = 2), null), reader.read("2", "{"))
        assertNull(reader.read("<", "<"))
    }

    /** 브리지를 새로 만들면 문자열이 같아도 처음부터 읽는다. */
    @Test
    fun newReaderStartsEmpty() {
        assertNotNull(reader().read("1", "7"))
        assertEquals(NativeStateReader.Change(HudState(revision = 1), LayerState(activeId = 7)), reader().read("1", "7"))
    }

    @Test
    fun readsTheContractByDefault() {
        val layers = """{"version":1,"ok":true,"revision":3,"data":{"activeId":1,"layers":[{"id":1,"name":"외곽",
            "color":"#DCEAFA","visible":true,"locked":false}]},"warnings":[],"error":null}"""
        val change = NativeStateReader().read("{}", layers)!!
        assertNull(change.hud)
        assertEquals(CadJson.layers(layers), change.layers)
        assertEquals(LayerInfo(1, "외곽", 0xFFDCEAFA, visible = true, locked = false), change.layers!!.layers.single())
    }
}
