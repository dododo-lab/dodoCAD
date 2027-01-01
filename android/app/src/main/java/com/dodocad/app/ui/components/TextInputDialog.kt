package com.dodocad.app.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.dodocad.app.R
import com.dodocad.app.bridge.CadError
import com.dodocad.app.bridge.CadTextPrompt
import com.dodocad.app.ui.theme.NumberStyle
import com.dodocad.app.ui.theme.PanelShape

/** 문자 입력창의 초안. 화면과 분리해 단위 테스트한다. */
data class TextDraft(val content: String, val height: String, val rotation: String) {
    val heightMm: Double? get() = height.toFiniteOrNull()?.takeIf { it > 0 }
    val rotationDeg: Double? get() = rotation.toFiniteOrNull()

    /** 처음으로 잘못된 항목. 이름은 네이티브 오류의 `field`와 같다. */
    val invalidField: String?
        get() = when {
            content.isBlank() -> FIELD_CONTENT
            heightMm == null -> FIELD_HEIGHT
            rotationDeg == null -> FIELD_ROTATION
            else -> null
        }

    companion object {
        const val FIELD_CONTENT = "content"
        const val FIELD_HEIGHT = "heightMm"
        const val FIELD_ROTATION = "rotationDeg"
    }
}

/**
 * 지정한 자리에 놓을 문자를 입력한다.
 *
 * @param defaultHeightMm 새 초안의 글자 높이. 이미 쓰던 초안은 바꾸지 않는다.
 * @param error 네이티브가 거부한 이유. 입력은 그대로 두고 해당 항목에 보여 준다.
 * @param busy 응답을 기다리는 중이면 참. 같은 문자를 두 번 놓지 않게 배치 버튼을 막는다.
 */
@Composable
fun TextInputDialog(
    prompt: CadTextPrompt,
    defaultHeightMm: Double,
    layerName: String,
    error: CadError?,
    busy: Boolean,
    onSubmit: (content: String, heightMm: Double, rotationDeg: Double) -> Unit,
    onCancel: () -> Unit,
) {
    var content by rememberSaveable(prompt.x, prompt.y) { mutableStateOf("") }
    var height by rememberSaveable(prompt.x, prompt.y) { mutableStateOf(defaultHeightMm.short()) }
    var rotation by rememberSaveable(prompt.x, prompt.y) { mutableStateOf("0") }
    // 고친 뒤에는 이전 오류를 감춘다. 새 응답이 오면 다시 보인다.
    var invalid by remember { mutableStateOf<String?>(null) }
    var shownError by remember(error) { mutableStateOf(error) }
    val focus = remember { FocusRequester() }

    fun edited() {
        invalid = null
        shownError = null
    }

    @Composable
    fun message(field: String, local: Int): String? =
        if (invalid == field) stringResource(local) else shownError?.takeIf { it.field == field }?.message

    CadDialog(
        title = stringResource(R.string.text_title),
        confirm = stringResource(R.string.text_place),
        confirmEnabled = !busy,
        onConfirm = {
            val draft = TextDraft(content, height, rotation)
            val (mm, degrees) = draft.heightMm to draft.rotationDeg
            invalid = draft.invalidField
            if (invalid == null && mm != null && degrees != null) onSubmit(content, mm, degrees)
        },
        onCancel = onCancel,
    ) {
        Text(
            stringResource(R.string.text_place_at, layerName, prompt.x.mm(), prompt.y.mm()),
            style = NumberStyle,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        DialogField(
            value = content,
            onValueChange = {
                content = it
                edited()
            },
            label = stringResource(R.string.text_content),
            error = message(TextDraft.FIELD_CONTENT, R.string.text_content_empty),
            modifier = Modifier.focusRequester(focus),
            singleLine = false,
        )
        DialogField(
            value = height,
            onValueChange = {
                height = it
                edited()
            },
            label = stringResource(R.string.text_height),
            error = message(TextDraft.FIELD_HEIGHT, R.string.text_height_invalid),
            keyboard = KeyboardType.Decimal,
        )
        DialogField(
            value = rotation,
            onValueChange = {
                rotation = it
                edited()
            },
            label = stringResource(R.string.text_rotation),
            error = message(TextDraft.FIELD_ROTATION, R.string.input_check),
            // 숫자 키보드에는 음수 부호가 없는 경우가 많다.
            keyboard = KeyboardType.Text,
        )
        // 잠긴 레이어처럼 특정 항목에 속하지 않는 이유.
        DialogError(shownError?.takeIf { it.field == null }?.message)
    }
    LaunchedEffect(Unit) { focus.requestFocus() }
}

/** 반복 입력까지 창에서 소비하고 키를 놓을 때 한 번만 닫는다. 시스템 뒤로 가기는 Dialog가 맡는다. */
internal fun Modifier.dismissOnEscape(close: () -> Unit): Modifier = onPreviewKeyEvent {
    if (it.key != Key.Escape) return@onPreviewKeyEvent false
    if (it.type == KeyEventType.KeyUp && !it.nativeKeyEvent.isCanceled) close()
    true
}

/** 키보드가 올라와도 버튼까지 스크롤할 수 있는 입력 대화상자. 뒤의 도면은 조작할 수 없다. */
@Composable
internal fun CadDialog(
    title: String,
    confirm: String,
    onConfirm: () -> Unit,
    onCancel: () -> Unit,
    confirmEnabled: Boolean = true,
    maxWidth: Dp = 420.dp,
    container: Color = MaterialTheme.colorScheme.surfaceContainer,
    content: @Composable ColumnScope.() -> Unit,
) {
    Dialog(
        onDismissRequest = onCancel,
        // 도면을 가리는 창 밖을 잘못 눌러 초안을 잃지 않도록 뒤로 가기와 취소 버튼으로만 닫는다.
        properties = DialogProperties(
            dismissOnClickOutside = false,
            usePlatformDefaultWidth = false,
            decorFitsSystemWindows = false,
        ),
    ) {
        Box(Modifier.dismissOnEscape(onCancel).fillMaxSize().safeDrawingPadding().imePadding().padding(16.dp), Alignment.Center) {
            Surface(
                modifier = Modifier.widthIn(max = maxWidth).fillMaxWidth(),
                shape = PanelShape,
                color = container,
                contentColor = MaterialTheme.colorScheme.onSurface,
            ) {
                Column(
                    Modifier.verticalScroll(rememberScrollState()).padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(title, Modifier.semantics { heading() }, style = MaterialTheme.typography.titleMedium)
                    content()
                    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp, Alignment.End)) {
                        TextButton(onClick = onCancel, modifier = Modifier.heightIn(min = 48.dp)) {
                            Text(stringResource(R.string.cancel))
                        }
                        TextButton(onConfirm, Modifier.heightIn(min = 48.dp), enabled = confirmEnabled) { Text(confirm) }
                    }
                }
            }
        }
    }
}

@Composable
internal fun DialogField(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    error: String?,
    modifier: Modifier = Modifier,
    singleLine: Boolean = true,
    keyboard: KeyboardType = KeyboardType.Text,
) {
    OutlinedTextField(
        value = value,
        onValueChange = onValueChange,
        modifier = modifier.fillMaxWidth(),
        label = { Text(label) },
        supportingText = error?.let { { DialogError(it) } },
        isError = error != null,
        keyboardOptions = KeyboardOptions(keyboardType = keyboard),
        singleLine = singleLine,
        minLines = if (singleLine) 1 else 3,
        maxLines = if (singleLine) 1 else 6,
    )
}

@Composable
internal fun DialogError(message: String?) {
    if (message == null) return
    Text(
        message,
        Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.labelMedium,
    )
}
