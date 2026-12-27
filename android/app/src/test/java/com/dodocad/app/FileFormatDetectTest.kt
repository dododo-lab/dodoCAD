package com.dodocad.app

import com.dodocad.app.viewmodel.ImportFormat
import com.dodocad.app.viewmodel.ReplacementQueue
import com.dodocad.app.viewmodel.detectImportFormat
import com.dodocad.app.viewmodel.drawingName
import com.dodocad.app.viewmodel.isUserFile
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FileFormatDetectTest {
    private fun detect(text: String) = detectImportFormat(text.toByteArray())

    @Test
    fun dwgNeedsSixBytes() {
        for (n in 0..5) assertEquals(ImportFormat.Dxf, detect("AC1032".take(n)))
        for (version in listOf("AC1009", "AC1015", "AC1018", "AC1021", "AC1024", "AC1027", "AC1032", "AC10ZZ")) {
            assertEquals(ImportFormat.Dwg, detect("$version\u0000\u0001"))
        }
        assertEquals(ImportFormat.Dxf, detect("AC2032"))
        assertEquals(ImportFormat.Dxf, detect(" AC1032"))
    }

    @Test
    fun jsonMayStartWithSpaces() {
        assertEquals(ImportFormat.Document, detect("{\"format\":\"dodocad\"}"))
        assertEquals(ImportFormat.Document, detect(" \t\r\n {"))
        assertEquals(ImportFormat.Dxf, detect("   "))
        assertEquals(ImportFormat.Dxf, detect("[{}]"))
        // JSON이 정한 공백이 아니다.
        assertEquals(ImportFormat.Dxf, detect("\u000B{"))
    }

    @Test
    fun everythingElseIsDxf() {
        assertEquals(ImportFormat.Dxf, detect("  0\r\nSECTION\r\n  2\r\nHEADER\r\n"))
        assertEquals(ImportFormat.Dxf, detect("AutoCAD Binary DXF\r\n\u001a\u0000"))
        assertEquals(ImportFormat.Dxf, detectImportFormat(ByteArray(64) { 0xFF.toByte() }))
    }

    @Test
    fun removesOneDrawingExtension() {
        for ((file, name) in mapOf(
            "평면도.dwg" to "평면도",
            "평면도.DWG" to "평면도",
            "냉매회로도-KPH833R-1.dwg" to "냉매회로도-KPH833R-1",
            "전기배선도-실내기_KPH833R (1).dwg" to "전기배선도-실내기_KPH833R (1)",
            "a.b.c.Dxf" to "a.b.c",
            "Bracket_01.dodo.json" to "Bracket_01",
            "Bracket_01.DODO.JSON" to "Bracket_01",
            "data.json" to "data",
            "backup.dwg.dxf" to "backup.dwg",
            "x.dodo.dwg" to "x.dodo",
            "report.pdf" to "report.pdf",
            "1024" to "1024",
        )) {
            assertEquals(name, drawingName(file))
        }
        for (empty in listOf("", ".dwg", ".dodo.json", "  .dxf")) assertNull(drawingName(empty))
    }

    @Test
    fun internalPathsAreRefused() {
        assertTrue(isUserFile("/storage/emulated/0/Download/a.dwg"))
        assertTrue(isUserFile("/mnt/user/0/primary/Download/냉매회로도-KPH833R-1.dwg"))
        for (path in listOf("/data/user/0/com.dodocad.app/files/autosave.dodo.json", "/data/data/x", "/proc/self/maps", "/storagex/a", "")) {
            assertFalse(path, isUserFile(path))
        }
    }

    @Test
    fun replacementsRunOneAtATime() {
        val queue = ReplacementQueue<String>()
        assertNull(queue.start())
        assertTrue(queue.offer("a"))
        assertFalse("기다리는 요청과 같다", queue.offer("a"))
        assertEquals("a", queue.start())
        assertFalse("진행 중인 요청과 같다", queue.offer("a"))
        assertTrue(queue.offer("b") && queue.offer("c"))
        assertNull("진행 중에는 다음을 시작하지 않는다", queue.start())
        assertEquals("a", queue.current)
        queue.finish()
        assertTrue("끝난 뒤에 다시 온 요청은 받는다", queue.offer("a"))
        val order = generateSequence { queue.start().also { queue.finish() } }.toList()
        assertEquals(listOf("b", "c", "a"), order)
        assertNull(queue.current)
    }
}
