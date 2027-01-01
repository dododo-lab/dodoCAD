package com.dodocad.app

import androidx.compose.ui.unit.dp
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.HudState
import com.dodocad.app.ui.components.SolidLayout
import com.dodocad.app.ui.layout.WindowLayout
import com.dodocad.app.ui.layout.WindowLayout.CompactLandscape
import com.dodocad.app.ui.layout.WindowLayout.ExpandedTablet
import com.dodocad.app.ui.layout.WindowLayout.MediumTablet
import com.dodocad.app.ui.layout.WindowLayout.Phone
import com.dodocad.app.viewmodel.CadPanel
import com.dodocad.app.viewmodel.CadUiState
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WindowLayoutTest {
    @Test
    fun breakpointsFollowContractOrder() {
        val cases = listOf(
            Triple(900, 479, CompactLandscape),
            Triple(1600, 479, CompactLandscape),
            Triple(400, 479, CompactLandscape),
            Triple(599, 480, Phone),
            Triple(411, 891, Phone),
            Triple(600, 480, MediumTablet),
            Triple(839, 520, MediumTablet),
            Triple(840, 480, MediumTablet),
            Triple(840, 519, MediumTablet),
            Triple(800, 1280, MediumTablet),
            Triple(840, 520, ExpandedTablet),
            Triple(1280, 800, ExpandedTablet),
            Triple(1600, 900, ExpandedTablet),
        )
        for ((w, h, expected) in cases) assertEquals("$w×$h", expected, WindowLayout.of(w.dp, h.dp))
    }

    @Test
    fun expandedStartsWithLayersDockAndRemembersLastTab() {
        val start = CadUiState().on(ExpandedTablet)
        assertTrue(start.docked)
        assertEquals(CadPanel.Layers, start.panel)
        val hidden = start.show(CadPanel.Keypad).hidePanel()
        assertEquals(CadPanel.None, hidden.panel)
        assertEquals(CadPanel.Keypad, hidden.lastPanel)
        assertEquals(CadPanel.None, CadUiState().on(Phone).panel)
        // 접어 둔 도크는 창 유형이 바뀌었다 돌아와도 접힌 채로 남는다.
        assertEquals(CadPanel.None, hidden.on(MediumTablet).on(ExpandedTablet).panel)
    }

    @Test
    fun onlyOverlaysCloseOnToolChangeOrBack() {
        val docked = CadUiState().on(ExpandedTablet)
        assertEquals(CadPanel.Layers, docked.hideOverlay().panel)
        assertFalse(docked.canGoBack)
        assertTrue(docked.copy(hud = HudState(tool = CadTool.Line)).canGoBack)
        val overlay = CadUiState().on(MediumTablet).show(CadPanel.Layers)
        assertTrue(overlay.canGoBack)
        assertEquals(CadPanel.None, overlay.hideOverlay().panel)
    }

    @Test
    fun dockKeepsDraftWhileOverlayDropsIt() {
        val docked = CadUiState().on(ExpandedTablet).show(CadPanel.Keypad)
        val typed = docked.copy(keypadDraft = docked.keypad.press('7'))
        assertEquals("7", typed.hidePanel().show(CadPanel.Layers).show(CadPanel.Keypad).keypad.text)
        assertEquals("7", typed.on(MediumTablet).keypad.text)
        assertNull(typed.on(MediumTablet).hidePanel().keypadDraft)
    }

    /** 고치기 전의 도크 키패드는 슬라이더로 바꾼 높이를 따른다. */
    @Test
    fun untouchedDockFollowsHeightButOverlayKeepsOpeningValue() {
        fun height(mm: Double) = HudState(solid = true, heightMm = mm)
        val docked = CadUiState(hud = height(18.0)).on(ExpandedTablet).show(CadPanel.Keypad)
        assertEquals("18.00", docked.keypad.text)
        assertEquals("42.00", docked.copy(hud = height(42.0)).keypad.text)
        val draft = docked.copy(keypadDraft = docked.keypad.press('5'))
        assertEquals("5", draft.copy(hud = height(42.0)).keypad.text)
        val overlay = CadUiState(hud = height(18.0)).on(Phone).show(CadPanel.Keypad)
        assertEquals("18.00", overlay.copy(hud = height(42.0)).keypad.text)
    }

    /** 3D 조작은 기기 이름이 아니라 도면 영역의 크기로 배치를 고른다. */
    @Test
    fun solidControlsFollowTheCanvas() {
        fun of(width: Int, height: Int) = SolidLayout.of(width.dp, height.dp)
        for ((w, h) in listOf(296 to 560, 336 to 180, 509 to 340, 576 to 800, 900 to 350)) {
            assertEquals("$w×$h", SolidLayout.Stacked, of(w, h))
        }
        for ((w, h) in listOf(510 to 349, 800 to 200)) assertEquals("$w×$h", SolidLayout.Split, of(w, h))
        for ((w, h) in listOf(510 to 199, 700 to 150)) assertEquals("$w×$h", SolidLayout.TopRow, of(w, h))
        assertEquals(listOf(true, false), listOf(239, 240).map { SolidLayout.collapses(it.dp) })
    }
}
