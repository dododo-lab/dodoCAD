package com.dodocad.app.viewmodel

import com.dodocad.app.bridge.CadResponse
import java.io.File
import java.io.IOException
import java.nio.file.Files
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
 * @param move 대상이 이미 있으면 실패해야 한다.
 */
class AutosaveRecovery(
    private val file: File,
    private val read: () -> ByteArray,
    private val suffix: () -> String = ::uniqueSuffix,
    private val move: (Path, Path) -> Unit = { from, to -> Files.move(from, to) },
) {
    fun recover(load: (ByteArray) -> CadResponse): AutosaveOutcome {
        if (!file.exists() && !File(file.path + ".bak").exists()) return AutosaveOutcome.Missing
        val data = try {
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

    private fun moveAside(): Boolean = try {
        move(file.toPath(), File("${file.path}.corrupt-${suffix()}").toPath())
        true
    } catch (_: IOException) {
        false
    } catch (_: SecurityException) {
        false
    }

    private companion object {
        /** 계약에 문서 전용 코드가 없어 `.dodo.json` 오류도 이 코드로 온다. */
        const val DOCUMENT_ERROR = "DXF_IO"

        fun uniqueSuffix(): String {
            val time = LocalDateTime.now().format(DateTimeFormatter.ofPattern("yyyyMMdd-HHmmss"))
            return "$time-${UUID.randomUUID().toString().take(8)}"
        }
    }
}
