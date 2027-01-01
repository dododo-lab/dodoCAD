package com.dodocad.app.viewmodel

import com.dodocad.app.bridge.CadResponse
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.NoSuchFileException
import java.nio.file.Path
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.UUID

enum class AutosaveOutcome {
    /** 복구할 파일이 없다. */
    Missing,
    Restored,

    /** 손상이 확정돼 원본을 다른 이름으로 옮겼다. */
    Quarantined,

    /** 읽지 못했거나 이유를 확정할 수 없어 원본을 그대로 뒀다. 이번 세션에는 덮어쓰면 안 된다. */
    Protected,
}

/**
 * 자동 저장 사본을 열고, 손상된 사본은 지우거나 덮어쓰지 않고 옆으로 옮긴다.
 *
 * @param read 중단된 저장의 백업 복구까지 마친 내용을 읽는다.
 * @param size 파일의 크기. 없으면 `null`이고 확인할 수 없으면 예외를 던져야 한다.
 * @param move 대상이 이미 있으면 실패해야 한다.
 */
class AutosaveRecovery(
    private val file: File,
    private val read: () -> ByteArray,
    private val suffix: () -> String = ::uniqueSuffix,
    private val size: (File) -> Long? = ::sizeOrNull,
    private val move: (Path, Path) -> Unit = { from, to -> Files.move(from, to) },
) {
    /** 저장이 중단되면 남는 이전 내용과 쓰다 만 새 내용. [read]는 `.bak`을 원본 자리로 되돌릴 수 있다. */
    private val backup = File("${file.path}.bak")
    private val partial = File("${file.path}.new")

    fun recover(load: (ByteArray) -> CadResponse): AutosaveOutcome {
        val data = try {
            val sizes = listOfNotNull(size(file), size(backup))
            if (sizes.isEmpty()) return AutosaveOutcome.Missing
            // 메모리에 올리기 전에 거른다. 어느 쪽을 읽게 될지는 읽어 봐야 알 수 있다.
            if (sizes.any { it > MAX_DRAWING_BYTES }) return AutosaveOutcome.Protected
            read()
        } catch (_: IOException) {
            return AutosaveOutcome.Protected
        } catch (_: SecurityException) {
            return AutosaveOutcome.Protected
        }
        val response = load(data)
        return when {
            response.ok -> AutosaveOutcome.Restored
            isCorrupt(data, response) && moveAside() -> AutosaveOutcome.Quarantined
            else -> AutosaveOutcome.Protected
        }
    }

    /** 문서 해석과 구조 검증의 실패만 손상이다. 새 버전, 너무 큰 파일, 내부 오류는 아니다. */
    private fun isCorrupt(data: ByteArray, response: CadResponse): Boolean =
        response.error?.code == DOCUMENT_ERROR && data.size <= MAX_DRAWING_BYTES

    /**
     * 원본과 남은 백업·임시 파일을 모두 옮긴다. 하나라도 남으면 다음 실행에서 되살아날 수 있어 실패로 본다.
     *
     * 중간에 실패해도 이미 옮긴 사본은 그대로 둔다.
     */
    private fun moveAside(): Boolean = try {
        // 읽는 동안 백업이 원본 자리로 옮겨졌을 수 있어 다시 찾는다.
        val left = listOf(file, backup, partial).filter { size(it) != null }
        val suffix = suffix()
        for (source in left) move(source.toPath(), File("${source.path}.corrupt-$suffix").toPath())
        file in left || backup in left
    } catch (_: IOException) {
        false
    } catch (_: SecurityException) {
        false
    }

    private companion object {
        /** 계약에 문서 전용 코드가 없어 `.dodo.json` 오류도 이 코드로 온다. */
        const val DOCUMENT_ERROR = "DXF_IO"

        fun sizeOrNull(file: File): Long? = try {
            Files.size(file.toPath())
        } catch (_: NoSuchFileException) {
            null
        }

        fun uniqueSuffix(): String {
            val time = LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss"))
            return "$time-${UUID.randomUUID().toString().take(8)}"
        }
    }
}
