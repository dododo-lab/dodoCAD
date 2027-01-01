package com.dodocad.app.viewmodel

import java.io.IOException

/**
 * 자동 저장 한 번. 내보낸 내용과 그 리비전·제목·저장 여부가 서로 어긋나지 않게 한다.
 *
 * [save]는 네이티브 요청을 기다리므로 명령을 직렬로 처리하는 곳에서만 부른다.
 *
 * @param export 앞서 보낸 편집까지 모두 반영한 문서. 실패하면 `null`.
 * @param revision 네이티브가 마지막으로 게시한 문서 리비전. 읽을 수 없으면 `null`.
 * @param blocked 아직 복구 중이거나 읽지 못한 복구 사본을 보호하는 중인지.
 * @param write 사본을 통째로 바꾼다. 실패하면 이전 사본을 남기고 [IOException]을 던진다.
 * @param remember 제목과 저장 여부를 함께 기록하고 성공했는지 돌려준다.
 */
class AutosaveWriter(
    private val export: () -> ByteArray?,
    private val revision: () -> String?,
    private val state: () -> CadUiState,
    private val blocked: () -> Boolean,
    private val write: (ByteArray) -> Unit,
    private val remember: (title: String, dirty: Boolean) -> Boolean,
) {
    private data class Meta(val title: String, val dirty: Boolean)

    /** 마지막으로 끝까지 저장한 리비전. 저장한 적이 없거나 다시 저장해야 하면 비어 있다. */
    @Volatile
    var autosavedRevision = ""
        private set
    private var autosavedMeta: Meta? = null

    private val enabled: Boolean get() = !blocked() && state().settings.autosaveEnabled

    /** 바뀐 것이 없어도 다음에 다시 저장하게 한다. */
    fun forget() {
        autosavedRevision = ""
    }

    /** 실패하면 완료로 표시하지 않아 다음 정지 시점에 다시 시도한다. */
    fun save() {
        if (!enabled) return
        val (data, exported) = exportStable() ?: return
        // 내보내는 동안 제목이나 저장 기준이 바뀌거나 자동 저장을 껐을 수 있다.
        val latest = state()
        if (!enabled) return
        val dirty = exported == null || (latest.savedRevision.isNotEmpty() && exported != latest.savedRevision)
        val meta = Meta(latest.title, dirty)
        val current = exported != null && exported == autosavedRevision
        if (current && meta == autosavedMeta) return
        if (!current) {
            try {
                write(data)
            } catch (_: IOException) {
                return
            }
        }
        if (!remember(meta.title, meta.dirty)) {
            // 사본과 기록이 어긋났으므로 둘 다 다시 쓴다.
            forget()
            return
        }
        autosavedMeta = meta
        autosavedRevision = exported.orEmpty()
    }

    /**
     * 문서와 그 리비전. 내보내기 앞뒤의 리비전이 같아야 그 문서의 것이다.
     *
     * 터치 편집은 이 작업과 나란히 들어올 수 있다. 편집이 끊이지 않으면 내용만 남기고 리비전은 `null`로 둔다.
     */
    private fun exportStable(): Pair<ByteArray, String?>? {
        var before = revision()
        var data: ByteArray? = null
        repeat(MAX_EXPORTS) {
            data = export() ?: return null
            val after = revision()?.takeIf(String::isNotEmpty) ?: return null
            if (after == before) return checkNotNull(data) to after
            before = after
        }
        return data?.let { it to null }
    }

    private companion object {
        const val MAX_EXPORTS = 3
    }
}
