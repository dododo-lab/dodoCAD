package com.dodocad.app

import android.util.AtomicFile
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.dodocad.app.bridge.CadJson
import com.dodocad.app.bridge.CadNativeBridge
import com.dodocad.app.bridge.CadPointer
import com.dodocad.app.bridge.CadTextPrompt
import com.dodocad.app.bridge.CadTool
import com.dodocad.app.bridge.CadTouchEvent
import com.dodocad.app.bridge.DimensionField
import com.dodocad.app.bridge.EntityDetails
import com.dodocad.app.bridge.HudState
import com.dodocad.app.bridge.LayerLineType
import com.dodocad.app.bridge.LayerProperty
import com.dodocad.app.bridge.ViewPreset
import com.dodocad.app.viewmodel.AutosaveOutcome
import com.dodocad.app.viewmodel.AutosaveRecovery
import com.dodocad.app.viewmodel.CadActions
import com.dodocad.app.viewmodel.PropertyDraft
import com.dodocad.app.viewmodel.PropertyField
import java.io.File
import java.io.IOException
import java.lang.reflect.Modifier
import java.nio.file.Files
import java.nio.file.Path
import org.junit.Assert.assertArrayEquals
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

            // v1.3에서 추가한 DWG 가져오기. 표본은 `export_dwg_sample` 예제로 만들었다.
            val dwg = InstrumentationRegistry.getInstrumentation().context.assets.open("sample.dwg").use { it.readBytes() }
            val imported = bridge.importDwg(dwg)
            assertTrue(imported.error?.message, imported.ok)
            assertTrue("표본 DWG는 경고 없이 열려야 한다: ${imported.warnings}", imported.warnings.isEmpty())
            assertEquals(listOf("외곽선", "중심선"), CadJson.layers(bridge.layersJson())!!.layers.map { it.name })
            val opened = checkNotNull(bridge.exportDocument())
            assertTrue(String(opened).contains("도면 표본"))
            for (bad in listOf(ByteArray(0), "AC1032".toByteArray(), dwg.copyOf(dwg.size / 2))) {
                val error = checkNotNull(bridge.importDwg(bad).error)
                assertEquals("DXF_IO", error.code)
                assertTrue(error.message.isNotEmpty())
            }
            assertArrayEquals("실패해도 열려 있던 도면은 그대로다", opened, bridge.exportDocument())
            // 한글이 들어 있는 도면의 PDF는 Android 시스템 글꼴의 벡터 외곽선(Form XObject)을 포함해야 한다.
            val dwgPdf = String(checkNotNull(bridge.exportPdf()), Charsets.ISO_8859_1)
            assertTrue(dwgPdf.startsWith("%PDF-1.4\n"))
            assertTrue("한글 벡터 글리프 Form XObject 누락", dwgPdf.contains("/Subtype /Form"))
            assertTrue("PDF 내보내기 한글 경고 없음", CadJson.hud(bridge.hudJson())!!.warnings.isEmpty())
        } finally {
            bridge.close()
            bridge.close()
        }
        assertEquals("INVALID_HANDLE", CadJson.response(bridge.hudJson()).error?.code)
        assertNull(bridge.exportPdf())
        assertNull(bridge.exportPdfWithOptions(options("all")))
        assertEquals("INVALID_HANDLE", bridge.importDwg(ByteArray(8)).error?.code)
    }

    private fun options(
        scope: String,
        orientation: String = "auto",
        frame: Boolean = true,
        color: String = "color",
        region: String? = null,
    ) = """{"scope":"$scope","orientation":"$orientation","showFrame":$frame,"colorMode":"$color"${
        region?.let { ""","region":$it""" }.orEmpty()
    }}"""

    /** v1.4에서 추가한 영역·선택·흑백 PDF. */
    @Test
    fun exportsPdfWithOptions() {
        val bridge = checkNotNull(CadNativeBridge.create(2f))
        fun hud() = checkNotNull(CadJson.hud(bridge.hudJson()))
        fun pdf(json: String) = String(checkNotNull(bridge.exportPdfWithOptions(json)) { "$json: ${hud().lastError}" }, Charsets.ISO_8859_1)
        try {
            // 기본 옵션은 기존 내보내기와 같은 파일이다.
            assertArrayEquals(bridge.exportPdf(), bridge.exportPdfWithOptions(options("all")))
            assertNull("선택이 없으면 실패한다", bridge.exportPdfWithOptions(options("selection")))
            assertEquals("NOT_FOUND", hud().lastError?.code)
            assertNull("영역이 없으면 실패한다", bridge.exportPdfWithOptions(options("region")))
            assertNull(hud().pdfRegion)

            bridge.setTool(CadTool.Text)
            assertTrue(bridge.submitDimension(DimensionField.Absolute, "0,0").ok)
            assertTrue(bridge.submitText("볼트 체결부", 7.0, 0.0).ok)
            bridge.setTool(CadTool.Select)

            val area = """{"minX":-60,"minY":-40,"maxX":60,"maxY":40}"""
            val bare = pdf(options("region", "landscape", frame = false, color = "monochrome", region = area))
            assertTrue(bare.startsWith("%PDF-1.4\n") && bare.endsWith("%%EOF\n"))
            assertTrue(bare.contains("/MediaBox [0 0 841.89 595.276]"))
            assertTrue("클립", bare.contains(" re W n\n"))
            assertTrue("한글 Form XObject", bare.contains("/Subtype /Form") && bare.contains(" Do\n"))
            val inks = Regex("(?m)^(.+) RG$").findAll(bare).map { it.groupValues[1] }.toSet()
            assertEquals("흑백은 한 잉크다", setOf("0.0902 0.1373 0.2"), inks)
            assertTrue("${hud().warnings}", hud().warnings.isEmpty())
            assertTrue(pdf(options("region", "portrait", region = area)).contains("/MediaBox [0 0 595.276 841.89]"))

            for (bad in listOf(
                "{",
                options("page"),
                options("all", "up"),
                options("region", region = "null"),
                options("region", region = """{"minX":60,"minY":-40,"maxX":-60,"maxY":40}"""),
                options("region", region = """{"minX":0,"minY":0,"maxX":0.000001,"maxY":40}"""),
            )) {
                assertNull(bad, bridge.exportPdfWithOptions(bad))
                assertNotNull(hud().lastError)
            }
        } finally {
            bridge.close()
        }
    }

    /** 확정한 영역은 HUD로 알리고, 창 없이도 두 점으로 지정할 수 있다. */
    @Test
    fun pdfAreaToolReportsItsState() {
        val bridge = checkNotNull(CadNativeBridge.create(2f))
        fun hud(): HudState {
            // 동기 호출이 앞선 비동기 명령의 처리를 기다려 준다.
            checkNotNull(bridge.exportDocument())
            return checkNotNull(CadJson.hud(bridge.hudJson()))
        }
        fun tap(x: Float, y: Float, time: Long) {
            val finger = listOf(CadPointer(0, "finger", x, y, 1f))
            bridge.touch(CadTouchEvent("down", 0, time, finger))
            bridge.touch(CadTouchEvent("up", 0, time + 1, finger))
        }
        try {
            bridge.setTool(CadTool.PdfArea)
            assertTrue(hud().run { capturingPdf && !pending && pdfRegion == null })
            tap(300f, 200f, 10)
            assertTrue(hud().run { pending && pdfRegion == null })
            tap(100f, 120f, 20)
            val region = checkNotNull(hud().pdfRegion)
            assertTrue(region.minX < region.maxX && region.minY < region.maxY)
            assertEquals(region.maxX - region.minX, region.widthMm, 1e-9)
            assertNotNull(bridge.exportPdfWithOptions(options("region")))
            assertNotNull("출력은 영역을 지우지 않는다", hud().pdfRegion)
            bridge.setTool(CadTool.PdfArea)
            assertNull(hud().pdfRegion)
            bridge.setTool(CadTool.Select)
            assertEquals(CadTool.Select, hud().tool)

            // 왼쪽에서 오른쪽으로 끌어 고른 객체만 내보낸다.
            assertNull(bridge.exportPdfWithOptions(options("selection")))
            fun corner(at: Float) = listOf(CadPointer(0, "mouse", at, at, 1f))
            bridge.touch(CadTouchEvent("down", 0, 30, corner(-4000f)))
            bridge.touch(CadTouchEvent("move", -1, 40, corner(4000f)))
            bridge.touch(CadTouchEvent("up", 0, 50, corner(4000f)))
            assertTrue(hud().selection.isNotEmpty())
            assertNotNull(bridge.exportPdfWithOptions(options("selection")))
        } finally {
            bridge.close()
        }
    }

    /** v1.5에서 추가한 범용 액션. 요청부터 HUD 요약까지 실제 라이브러리로 왕복한다. */
    @Test
    fun executesActions() {
        val bridge = checkNotNull(CadNativeBridge.create(2f))
        fun hud() = checkNotNull(CadJson.hud(bridge.hudJson()))
        fun changed(request: String): Boolean {
            val response = bridge.executeAction(request)
            assertTrue("$request: ${response.error}", response.ok)
            return response.data!!.getBoolean("changed")
        }
        try {
            val revision = hud().docRevision
            assertNull(hud().selectionSummary)
            assertTrue(changed(CadActions.selectAll()))
            assertFalse(changed(CadActions.selectAll()))
            assertEquals(hud().selection.size, hud().selectionSummary?.count)
            assertNull("여러 레이어가 섞여 있다", hud().selectionSummary?.layerId)
            assertTrue(changed(CadActions.clearSelection()))
            assertEquals("선택은 도면을 바꾸지 않는다", revision, hud().docRevision)

            val empty = bridge.executeAction(CadActions.setEntityConstruction(true)).error
            assertEquals("NOT_FOUND", empty?.code)
            for (bad in listOf("", "{", "[]", "{}", """{"action":"nope"}""", """{"action":"selectAll","x":1}""")) {
                val error = checkNotNull(bridge.executeAction(bad).error)
                assertEquals(bad, "INVALID_EVENT", error.code)
                assertEquals("요청 형식을 확인하세요", error.message)
            }

            // 빈 도면에 문자 하나를 놓고 고친다.
            assertTrue(changed(CadActions.selectAll()))
            bridge.setTool(CadTool.Delete)
            bridge.setTool(CadTool.Text)
            assertTrue(bridge.submitDimension(DimensionField.Absolute, "10,20").ok)
            assertTrue(bridge.submitText("가", 5.0, 0.0).ok)
            assertTrue(changed(CadActions.selectAll()))
            val text = hud().selectionSummary?.entity as EntityDetails.Text
            val content = "첫째 \"줄\"\n둘째 \\ 줄"
            val draft = PropertyDraft(text).type(PropertyField.Content, content).type(PropertyField.Height, "7,5")
            assertTrue(changed(checkNotNull(draft.request())))
            assertEquals(text.copy(content = content, heightMm = 7.5), hud().selectionSummary?.entity)

            assertTrue(changed(CadActions.setEntityLayer(8)))
            assertEquals(8L, hud().selectionSummary?.layerId)
            assertTrue(changed(CadActions.rectangularArray(2, 3, 20.0, -20.0)))
            assertEquals(6 to 1, hud().entityCount to hud().selection.size)
            bridge.undo()
            assertTrue(changed(CadActions.polarArray(0.0, 0.0, 4, 360.0, true)))
            assertEquals(4, hud().entityCount)
            val over = checkNotNull(bridge.executeAction(CadActions.rectangularArray(1, 502, 1.0, 1.0)).error)
            assertEquals("INVALID_DIMENSION" to "사본은 최대 500개까지 만들 수 있습니다. 개수를 줄이세요.", over.code to over.message)
            assertEquals("rows", bridge.executeAction(CadActions.rectangularArray(0, 2, 1.0, 1.0)).error?.field)
            assertEquals(4, hud().entityCount)
        } finally {
            bridge.close()
        }
        assertEquals("INVALID_HANDLE", bridge.executeAction(CadActions.selectAll()).error?.code)
    }

    /** v0.10에서 더한 액션. 진입점은 그대로 하나이고, 결과는 HUD와 레이어 응답에 실려 온다. */
    @Test
    fun executesTopologyLayerAndViewActions() {
        val bridge = checkNotNull(CadNativeBridge.create(2f))
        fun hud() = checkNotNull(CadJson.hud(bridge.hudJson()))
        fun layers() = checkNotNull(CadJson.layers(bridge.layersJson())).layers
        fun changed(request: String): Boolean {
            val response = bridge.executeAction(request)
            assertTrue("$request: ${response.error}", response.ok)
            return response.data!!.getBoolean("changed")
        }
        try {
            assertTrue(hud().showGrid)
            assertTrue(changed(CadActions.setGridVisible(false)))
            assertFalse(changed(CadActions.setGridVisible(false)))
            assertFalse(hud().showGrid)
            assertEquals(hud().entityCount, layers().sumOf { it.entityCount!! })

            assertTrue(changed(CadActions.updateLayer(2, " 가공선 ", "#123456", LayerLineType.Hidden, true)))
            val layer = layers().first { it.id == 2L }
            assertEquals(Triple("가공선", 0xFF123456, LayerLineType.Hidden), Triple(layer.name, layer.color, layer.lineType))
            assertEquals("name", bridge.executeAction(CadActions.updateLayer(3, "가공선", "#123456", LayerLineType.Center, false)).error?.field)

            assertEquals("INVALID_EVENT", bridge.executeAction(CadActions.setView3D(ViewPreset.Top)).error?.code)
            bridge.setSolidMode(true)
            for (preset in ViewPreset.entries) assertTrue(bridge.executeAction(CadActions.setView3D(preset)).ok)
            val solid = checkNotNull(hud().solidSummary)
            assertTrue(solid.volumeMm3 > 0 && solid.triangleCount > 0)
            assertTrue(bridge.submitDimension(DimensionField.Height, "40").ok)
            assertEquals(40.0, hud().solidSummary!!.heightMm, 1e-9)
            bridge.setSolidMode(false)

            // 세 선을 잇고, 닫았다가 다시 나눈다.
            assertTrue(changed(CadActions.selectAll()))
            bridge.setTool(CadTool.Delete)
            bridge.setTool(CadTool.Line)
            for (point in listOf("0,0", "30,0", "30,20", "0,20")) {
                assertTrue(bridge.submitDimension(DimensionField.Absolute, point).ok)
            }
            assertTrue(changed(CadActions.selectAll()))
            assertTrue(hud().selectionSummary!!.run { canJoin && !canExplode })
            assertTrue(changed(CadActions.join()))
            val joined = hud().selectionSummary!!.entity as EntityDetails.Polyline
            assertTrue(joined.canClose && !joined.closed)
            assertTrue(changed(CadActions.setPolylineClosed(joined.id, true)))
            assertEquals(600.0, (hud().selectionSummary!!.entity as EntityDetails.Polyline).areaMm2!!, 1e-9)
            assertTrue(changed(CadActions.explode()))
            assertEquals(4, hud().selection.size)
            bridge.undo()
            assertTrue(changed(CadActions.setGridVisible(true)))
            assertEquals(listOf(joined.id), hud().selection)
        } finally {
            bridge.close()
        }
    }

    /** 실제 저장 형식과 오류 코드로 확인하는 자동 저장 복구. */
    @Test
    fun recoversOrPreservesAutosave() {
        val directory = File(InstrumentationRegistry.getInstrumentation().targetContext.cacheDir, "autosave-test")
        directory.deleteRecursively()
        assertTrue(directory.mkdirs())
        val file = File(directory, "autosave.dodo.json")
        val bridge = checkNotNull(CadNativeBridge.create(2f))
        fun recover(move: (Path, Path) -> Unit = { a, b -> Files.move(a, b) }) =
            AutosaveRecovery(file, AtomicFile(file)::readFully, move = move).recover(bridge::importDocument)
        try {
            assertEquals(AutosaveOutcome.Missing, recover())
            val document = checkNotNull(bridge.exportDocument())
            file.writeBytes(document)
            assertEquals(AutosaveOutcome.Restored, recover())

            val newer = String(document).replaceFirst("\"version\": 1", "\"version\": 2").toByteArray()
            file.writeBytes(newer)
            assertEquals("새 버전은 손상이 아니다", AutosaveOutcome.Protected, recover())
            assertArrayEquals(newer, file.readBytes())

            val broken = document.copyOf(document.size / 2)
            file.writeBytes(broken)
            assertEquals(AutosaveOutcome.Protected, recover { _, _ -> throw IOException("모의") })
            assertArrayEquals(broken, file.readBytes())
            assertEquals(AutosaveOutcome.Quarantined, recover())
            assertFalse(file.exists())
            val kept = directory.listFiles()!!.single()
            assertTrue(kept.name, kept.name.startsWith("autosave.dodo.json.corrupt-"))
            assertArrayEquals(broken, kept.readBytes())
            assertEquals("다시 실행하면 새로 시작한다", AutosaveOutcome.Missing, recover())
            // 중단된 저장의 백업만 남은 손상도 되살아나지 않는다.
            File(directory, "autosave.dodo.json.bak").writeBytes(broken)
            File(directory, "autosave.dodo.json.new").writeBytes(broken)
            assertEquals(AutosaveOutcome.Quarantined, recover())
            assertTrue(directory.list()!!.all { ".corrupt-" in it })
            assertEquals(AutosaveOutcome.Missing, recover())
            assertArrayEquals("실패해도 열려 있던 도면은 그대로다", document, bridge.exportDocument())
        } finally {
            bridge.close()
            directory.deleteRecursively()
        }
    }

    /** 등록은 `JNI_OnLoad`가 이름과 시그니처까지 대조하므로, 로드에 성공하고 선언 수가 같으면 빠진 메서드가 없다. */
    @Test
    fun declaresEveryContractMethod() {
        val native = NativeBridge::class.java.declaredMethods.filter { Modifier.isNative(it.modifiers) }
        assertEquals(29, native.size)
    }
}
