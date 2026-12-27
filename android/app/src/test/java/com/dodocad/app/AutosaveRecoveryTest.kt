package com.dodocad.app

import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.CadResponse
import com.dodocad.app.viewmodel.AutosaveOutcome
import com.dodocad.app.viewmodel.AutosaveRecovery
import java.io.File
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class AutosaveRecoveryTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val file: File by lazy { File(folder.root, "autosave.dodo.json") }

    private fun response(code: String?) =
        CadResponse(code == null, 1, null, emptyList(), code?.let { CadError(it, "이유", null) })

    private fun recover(recovery: AutosaveRecovery, code: String?) = recovery.recover { response(code) }

    @Test
    fun missingFileStartsFresh() {
        val recovery = AutosaveRecovery(file, { throw AssertionError("읽지 않는다") })
        assertEquals(AutosaveOutcome.Missing, recover(recovery, null))
    }

    @Test
    fun goodFileIsRestoredInPlace() {
        file.writeText("도면")
        val outcome = AutosaveRecovery(file, file::readBytes).recover {
            assertEquals("도면", String(it))
            response(null)
        }
        assertEquals(AutosaveOutcome.Restored, outcome)
        assertTrue(file.exists())
    }

    @Test
    fun corruptFilesAreKeptAside() {
        for (text in listOf("첫째", "둘째")) {
            file.writeText(text)
            assertEquals(AutosaveOutcome.Quarantined, recover(AutosaveRecovery(file, file::readBytes), "DXF_IO"))
            assertFalse(file.exists())
        }
        val kept = folder.root.listFiles()!!.toList()
        assertEquals(setOf("첫째", "둘째"), kept.map(File::readText).toSet())
        val name = Regex("""autosave\.dodo\.json\.corrupt-\d{8}-\d{6}-[0-9a-f]{8}""")
        assertTrue("$kept", kept.all { name.matches(it.name) })
    }

    /** 같은 이름이 이미 있거나 옮길 수 없으면 어느 쪽도 덮어쓰지 않는다. */
    @Test
    fun failedMovePreservesBothFiles() {
        file.writeText("새것")
        val taken = File(folder.root, "autosave.dodo.json.corrupt-같음").apply { writeText("옛것") }
        assertEquals(AutosaveOutcome.Protected, recover(AutosaveRecovery(file, file::readBytes, suffix = { "같음" }), "DXF_IO"))
        assertEquals("새것" to "옛것", file.readText() to taken.readText())
        for (failure in listOf(IOException(), SecurityException())) {
            val recovery = AutosaveRecovery(file, file::readBytes, move = { _, _ -> throw failure })
            assertEquals(AutosaveOutcome.Protected, recover(recovery, "DXF_IO"))
        }
        assertEquals("새것", file.readText())
    }

    /** 새 버전, 내부 오류와 읽기 실패는 손상으로 단정하지 않는다. */
    @Test
    fun uncertainFailuresPreserveTheOriginal() {
        file.writeText("도면")
        for (code in listOf("UNSUPPORTED_VERSION", "INTERNAL", "INVALID_HANDLE")) {
            assertEquals(code, AutosaveOutcome.Protected, recover(AutosaveRecovery(file, file::readBytes), code))
        }
        for (failure in listOf(IOException(), SecurityException())) {
            assertEquals(AutosaveOutcome.Protected, recover(AutosaveRecovery(file, { throw failure }), "DXF_IO"))
        }
        assertEquals("도면", file.readText())
        assertEquals(1, folder.root.listFiles()!!.size)
        // 중단된 저장의 백업만 남은 경우도 파일이 있는 것으로 본다.
        val backup = File(folder.root, "autosave.dodo.json.bak")
        assertTrue(file.renameTo(backup))
        assertEquals(AutosaveOutcome.Protected, recover(AutosaveRecovery(file, { throw IOException() }), null))
    }
}
