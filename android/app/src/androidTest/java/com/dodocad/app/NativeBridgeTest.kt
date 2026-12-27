package com.dodocad.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.CadNativeBridge
import com.dodocad.app.bridge.CadPointer
import com.dodocad.app.bridge.CadTextPrompt
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.CadTouchEvent
import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.LayerProperty
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** 실제 기기에서 라이브러리 로드와 모든 JNI 시그니처를 확인한다. */
@RunWith(AndroidJUnit4::class)
class NativeBridgeTest {
    @Test
    fun sessionRoundTrip() {
        val bridge = checkNotNull(CadNativeBridge.create(2f))
        try {
            val hud = checkNotNull(CadJson.hud(bridge.hudJson()))
            assertEquals(18.0, hud.heightMm, 0.0)
            val layers = checkNotNull(CadJson.layers(bridge.layersJson()))
            assertEquals(8, layers.layers.size)
            assertTrue(bridge.setLayer(1, LayerProperty.Locked, true).ok)
            assertFalse(bridge.submitDimension(DimensionField.Height, "0").ok)

            assertTrue(bridge.setLayer(1, LayerProperty.Locked, false).ok)

            // v1.1에서 추가한 네 메서드. JSON 봉투와 HUD 반영까지 확인한다.
            assertTrue(bridge.setGridStep(25.0).data!!.getBoolean("changed"))
            assertFalse(bridge.setGridStep(Double.NaN).ok)
            assertEquals(25.0, CadJson.hud(bridge.hudJson())!!.gridStepMm, 0.0)

            assertTrue(bridge.addLayer("배관", "#C19AFF").ok)
            assertEquals("name", bridge.addLayer("배관", "#C19AFF").error?.field)
            val added = CadJson.layers(bridge.layersJson())!!
            assertEquals("배관", added.layers.last().name)
            assertEquals(added.layers.last().id, added.activeId)
            assertTrue(bridge.deleteLayer(added.layers.last().id).ok)
            assertEquals("NOT_FOUND", bridge.deleteLayer(999).error?.code)

            assertFalse(bridge.submitText("가", 5.0, 0.0).ok)
            bridge.setTool(CadTool.Text)
            assertTrue(bridge.submitDimension(DimensionField.Absolute, "12.5,-8").ok)
            assertEquals(CadTextPrompt(12.5, -8.0, 5.0), CadJson.hud(bridge.hudJson())!!.textPrompt)
            assertFalse(bridge.submitText(" ", 5.0, 0.0).ok)
            assertTrue(bridge.submitText("첫째 줄\n둘째 줄", 7.0, 90.0).ok)
            assertNull(CadJson.hud(bridge.hudJson())!!.textPrompt)
            assertTrue(String(checkNotNull(bridge.exportDocument())).contains("첫째 줄\\n둘째 줄"))
            bridge.setTool(CadTool.Select)

            // v0.3 확장 이벤트. 뒤이은 동기 호출이 앞선 명령의 처리를 기다려 준다.
            val mouse = listOf(CadPointer(0, "mouse", 10f, 10f, 0f))
            bridge.touch(CadTouchEvent(CadTouchEvent.SCROLL, -1, 1, mouse, scrollY = 1f))
            bridge.touch(CadTouchEvent("down", 0, 2, mouse, buttonState = 2))
            bridge.touch(CadTouchEvent("cancel", -1, 3, mouse))
            bridge.setBarsOverlay(false)
            checkNotNull(bridge.exportDocument())
            assertNull(CadJson.hud(bridge.hudJson())!!.lastError)

            val dxf = checkNotNull(bridge.exportDxf())
            assertTrue(bridge.importDxf(dxf).ok)
            assertFalse(bridge.importDxf(ByteArray(0)).ok)
            val document = checkNotNull(bridge.exportDocument())
            assertTrue(bridge.importDocument(document).ok)
            assertNotNull(bridge.exportStl())

            // v1.2에서 추가한 PDF 내보내기.
            val pdf = String(checkNotNull(bridge.exportPdf()), Charsets.ISO_8859_1)
            assertTrue(pdf.startsWith("%PDF-1.4\n"))
            assertTrue(pdf.endsWith("%%EOF\n"))
            assertTrue(pdf.contains("/BaseFont /Helvetica"))
        } finally {
            bridge.close()
            bridge.close()
        }
        assertEquals("INVALID_HANDLE", CadJson.response(bridge.hudJson()).error?.code)
        assertNull(bridge.exportPdf())
    }
}
