package com.dodocad.app

import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.CadResponse
import com.dodocad.app.viewmodel.AutosaveOutcome
import com.dodocad.app.viewmodel.AutosaveRecovery
import com.dodocad.app.viewmodel.MAX_DRAWING_BYTES
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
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

    private val backup: File by lazy { File(folder.root, "autosave.dodo.json.bak") }
    private val partial: File by lazy { File(folder.root, "autosave.dodo.json.new") }

    /** 디스크를 차지하지 않는 희소 파일. */
    private fun File.sparse(size: Long) = RandomAccessFile(this, "rw").use { it.setLength(size) }

    private fun names() = folder.root.list()!!.toSet()

    /** 너무 큰 사본은 어느 쪽이든 메모리에 올리기 전에 보호한다. */
    @Test
    fun oversizedCopiesAreNeverRead() {
        val limit = MAX_DRAWING_BYTES.toLong()
        val untouched = AutosaveRecovery(
            file,
            read = { throw AssertionError("읽지 않는다") },
            move = { _, _ -> throw AssertionError("옮기지 않는다") },
        )
        fun refused() = assertEquals(
            AutosaveOutcome.Protected,
            untouched.recover { throw AssertionError("열지 않는다") },
        )
        file.sparse(limit + 1)
        refused()
        file.writeText("도면")
        backup.sparse(limit + 1)
        refused()
        assertTrue(file.delete())
        refused()
        assertEquals(limit + 1, backup.length())
        backup.sparse(limit)
        assertEquals("정확히 한도면 읽는다", AutosaveOutcome.Restored, recover(AutosaveRecovery(file, { ByteArray(1) }), null))
    }

    @Test
    fun unknownSizeIsProtected() {
        for (failure in listOf(IOException(), SecurityException())) {
            val recovery = AutosaveRecovery(file, { throw AssertionError("읽지 않는다") }, size = { throw failure })
            assertEquals(AutosaveOutcome.Protected, recover(recovery, null))
        }
    }

    /** 백업만 남았거나 셋이 함께 있어도 모두 옮겨 다음 실행에서 되살아나지 않는다. */
    @Test
    fun everyLeftoverIsQuarantined() {
        for (sources in listOf(listOf(backup), listOf(file, backup, partial), listOf(backup, partial))) {
            sources.forEach { it.writeText(it.name) }
            val recovery = AutosaveRecovery(file, { byteArrayOf(1) }, suffix = { "가" })
            assertEquals(AutosaveOutcome.Quarantined, recover(recovery, "DXF_IO"))
            assertEquals(sources.map { "${it.name}.corrupt-가" }.toSet(), names())
            for (kept in folder.root.listFiles()!!) assertEquals(kept.name.removeSuffix(".corrupt-가"), kept.readText())
            val restarted = AutosaveRecovery(file, { throw AssertionError("남은 것이 없다") })
            assertEquals(AutosaveOutcome.Missing, recover(restarted, null))
            // 이어진 정상 저장은 그대로 복구된다.
            file.writeText("새 도면")
            assertEquals(AutosaveOutcome.Restored, recover(AutosaveRecovery(file, file::readBytes), null))
            folder.root.listFiles()!!.forEach { assertTrue(it.delete()) }
        }
    }

    /** 읽는 동안 백업이 원본 자리로 돌아간 경우. */
    @Test
    fun backupRestoredWhileReadingIsQuarantined() {
        backup.writeText("손상")
        val read = {
            assertTrue(backup.renameTo(file))
            file.readBytes()
        }
        assertEquals(AutosaveOutcome.Quarantined, recover(AutosaveRecovery(file, read, suffix = { "가" }), "DXF_IO"))
        assertEquals(setOf("autosave.dodo.json.corrupt-가"), names())
    }

    /** 일부만 옮겼으면 저장을 막고, 옮긴 사본과 남은 파일을 모두 지킨다. */
    @Test
    fun partialQuarantineIsProtected() {
        file.writeText("원본")
        backup.writeText("백업")
        val taken = File(folder.root, "autosave.dodo.json.bak.corrupt-가").apply { writeText("옛것") }
        val recovery = AutosaveRecovery(file, { byteArrayOf(1) }, suffix = { "가" })
        assertEquals(AutosaveOutcome.Protected, recover(recovery, "DXF_IO"))
        assertEquals("옛것" to "백업", taken.readText() to backup.readText())
        assertEquals("원본", File(folder.root, "autosave.dodo.json.corrupt-가").readText())
    }
}
