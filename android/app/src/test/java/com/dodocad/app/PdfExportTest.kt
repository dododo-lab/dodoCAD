package com.dodocad.app

import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.PdfRegion
import com.dodocad.app.ui.components.areaMm
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.PdfColorMode
import com.dodocad.app.viewmodel.PdfExportRequest
import com.dodocad.app.viewmodel.PdfExportScope
import com.dodocad.app.viewmodel.PdfOrientation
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
}
