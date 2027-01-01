package com.dodocad.app

import com.dodocad.app.bridge.HudState
import com.dodocad.app.viewmodel.AppSettings
import com.dodocad.app.viewmodel.AutosaveWriter
import com.dodocad.app.viewmodel.CadUiState
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** 사본의 내용, 리비전과 두 기록이 언제나 같은 시점의 도면을 가리키는지 확인한다. */
class AutosaveWriterTest {
    private var document = "1:0"
    private var published: String? = "1:0"
    private var state = CadUiState(title = "가", savedRevision = "1:0")
    private var blocked = false
    private var exportable = true
    private var onExport: () -> Unit = {}
    private var failWrite = false
    private var failRemember = false

    private var exports = 0
    private var writes = 0
    private var file: String? = null
    private var recorded: Pair<String, Boolean>? = null

    private val writer = AutosaveWriter(
        export = {
            exports += 1
            // 네이티브는 앞선 명령을 모두 처리한 상태를 게시한 뒤에 돌려준다.
            if (published != null) published = document
            val data = document.toByteArray()
            onExport()
            data.takeIf { exportable }
        },
        revision = { published },
        state = { state },
        blocked = { blocked },
        write = {
            if (failWrite) throw IOException("모의")
            writes += 1
            file = String(it)
        },
        remember = { title, dirty ->
            if (!failRemember) recorded = title to dirty
            !failRemember
        },
    )

    @Test
    fun savesTheLatestStateNotTheRequestedOne() {
        // 대기하는 동안 도면을 바꾸고 다른 이름으로 저장한 뒤 한 번 더 편집했다.
        document = "2:7"
        state = state.copy(title = "나", savedRevision = "2:5")
        writer.save()
        assertEquals("2:7" to "2:7", file to writer.autosavedRevision)
        assertEquals("나" to true, recorded)
        // 화면이 아직 받지 못한 리비전이어도 네이티브의 값으로 판단한다.
        assertEquals("", state.hud.docRevision)
    }

    /** 내보내는 사이에 들어온 편집의 리비전을 이전 내용에 붙이지 않는다. */
    @Test
    fun editDuringExportIsExportedAgain() {
        onExport = {
            onExport = {}
            document = "1:1"
            published = "1:1"
        }
        writer.save()
        assertEquals("1:1" to "1:1", file to writer.autosavedRevision)
        assertEquals("가" to true, recorded)
        assertEquals(1, writes)
    }

    /** 편집이 끊이지 않으면 내용은 남기되 저장을 마쳤다고 표시하지 않는다. */
    @Test
    fun endlessEditsNeverCountAsSaved() {
        var n = 0
        onExport = {
            n += 1
            document = "1:$n"
            published = "1:$n"
        }
        writer.save()
        assertEquals(1, writes)
        assertEquals("가" to true, recorded)
        assertEquals("", writer.autosavedRevision)
    }

    @Test
    fun unchangedDocumentIsWrittenOnce() {
        writer.save()
        writer.save()
        assertEquals(1, writes)
        assertEquals("가" to false, recorded)
        // 같은 내용을 다른 이름으로 저장하면 기록만 고친다.
        document = "1:3"
        writer.save()
        assertEquals("가" to true, recorded)
        state = state.copy(title = "다", savedRevision = "1:3")
        writer.save()
        assertEquals(2 to ("다" to false), writes to recorded)
        // 자동 저장을 껐다 켜면 다시 남긴다.
        writer.forget()
        writer.save()
        assertEquals(3, writes)
    }

    @Test
    fun nothingIsWrittenWithoutATrustworthyState() {
        fun refused(reason: String) {
            writer.save()
            assertNull(reason, file)
            assertNull(reason, recorded)
            assertEquals(reason, "", writer.autosavedRevision)
        }
        blocked = true
        refused("보호 중")
        assertEquals(0, exports)
        blocked = false
        state = state.copy(settings = AppSettings(autosaveEnabled = false))
        refused("꺼짐")
        assertEquals(0, exports)
        state = state.copy(settings = AppSettings())
        onExport = { state = state.copy(settings = AppSettings(autosaveEnabled = false)) }
        refused("내보내는 동안 꺼짐")
        onExport = {}
        state = state.copy(settings = AppSettings())
        exportable = false
        refused("내보내기 실패")
        exportable = true
        published = null
        refused("HUD 해석 실패")
        document = ""
        published = ""
        refused("빈 리비전")
    }

    @Test
    fun failuresKeepTheOldRecordAndRetry() {
        writer.save()
        document = "1:1"
        failWrite = true
        writer.save()
        assertEquals("1:0" to ("가" to false), file to recorded)
        assertEquals("1:0", writer.autosavedRevision)
        failWrite = false
        // 사본은 썼지만 기록에 실패했다.
        failRemember = true
        writer.save()
        assertEquals("1:1" to "", file to writer.autosavedRevision)
        failRemember = false
        writer.save()
        assertEquals(3, writes)
        assertEquals("1:1" to ("가" to true), writer.autosavedRevision to recorded)
    }

    /** 화면의 저장 여부와 같은 규칙이다. */
    @Test
    fun dirtyMatchesTheScreen() {
        for (saved in listOf("", "1:0", "unsaved")) {
            state = CadUiState(title = "가", savedRevision = saved, hud = HudState(docRevision = "1:0"))
            writer.forget()
            writer.save()
            assertEquals(saved, state.dirty, recorded!!.second)
        }
    }
}
