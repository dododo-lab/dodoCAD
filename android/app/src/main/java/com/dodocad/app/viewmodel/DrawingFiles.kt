package com.dodocad.app.viewmodel

/** 읽을 도면 파일의 상한. 네이티브의 입력 상한과 같다. */
const val MAX_DRAWING_BYTES = 128 * 1024 * 1024

enum class ImportFormat { Dwg, Document, Dxf }

/** 내용의 첫 바이트로 형식을 정한다. 확장자와 MIME은 믿지 않는다. 실제 버전과 손상 여부는 각 리더가 판정한다. */
fun detectImportFormat(data: ByteArray): ImportFormat {
    val dwg = data.size >= 6 && DWG_MAGIC.indices.all { data[it] == DWG_MAGIC[it].code.toByte() }
    if (dwg) return ImportFormat.Dwg
    val first = data.firstOrNull { it.toInt().toChar() !in JSON_SPACE }
    return if (first == '{'.code.toByte()) ImportFormat.Document else ImportFormat.Dxf
}

private const val DWG_MAGIC = "AC10"
private const val JSON_SPACE = " \t\r\n"

/** 긴 것부터 비교해 `.dodo.json`이 `.json`만 떼이지 않게 한다. */
private val EXTENSIONS = listOf(".dodo.json", ".json", ".dwg", ".dxf")

/** 도면 확장자 하나만 뗀 이름. 이름 안의 점은 남기고, 남는 글자가 없으면 `null`. */
fun drawingName(fileName: String): String? {
    val extension = EXTENSIONS.firstOrNull { fileName.endsWith(it, ignoreCase = true) }.orEmpty()
    return fileName.dropLast(extension.length).trim().ifEmpty { null }
}

/** 외부 앱이 넘긴 `file` 경로가 사용자 저장소의 파일인지. 앱 내부 파일을 도면으로 읽게 하는 요청을 막는다. */
fun isUserFile(canonicalPath: String): Boolean = USER_ROOTS.any(canonicalPath::startsWith)

private val USER_ROOTS = listOf("/storage/", "/mnt/")

/**
 * 도면을 바꾸는 요청의 순서. 한 번에 하나만 확인하고 연다.
 *
 * 진행 중이거나 기다리는 요청과 같은 요청은 버리고, 끝난 뒤에 다시 온 요청은 받는다.
 */
class ReplacementQueue<T : Any> {
    private val waiting = ArrayDeque<T>()

    var current: T? = null
        private set

    fun offer(request: T): Boolean {
        if (request == current || request in waiting) return false
        waiting.addLast(request)
        return true
    }

    /** 진행 중인 요청이 없을 때만 다음 요청을 시작한다. */
    fun start(): T? {
        if (current != null) return null
        current = waiting.removeFirstOrNull()
        return current
    }

    /** 성공·실패·취소와 관계없이 진행 중인 요청을 끝낸다. */
    fun finish() {
        current = null
    }
}
