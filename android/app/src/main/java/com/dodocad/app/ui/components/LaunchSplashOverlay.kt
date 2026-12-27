package com.dodocad.app.ui.components

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.CacheDrawScope
import androidx.compose.ui.draw.DrawResult
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathMeasure
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.dodocad.app.R
import kotlin.math.min

/** 108×108 좌표의 `Do+CAD` 마크. 원본은 `docs/design/brand/dodocad_logo_mark.svg`이다. */
internal object BrandMark {
    const val FRAME = "M39 37.5H43C49 37.5 53 41.5 53 47.5S49 57.5 43 57.5H33.5V43"
    const val CORNER = "M31 35H36V40H31Z"
    const val GUIDE = "M59 36H76M59 33.5V38.5M76 33.5V38.5"
    const val RING = "M68 42.25A7.75 7.75 0 1 1 68 57.75A7.75 7.75 0 1 1 68 42.25Z"
    const val CORE = "M68 47.5A2.5 2.5 0 1 1 68 52.5A2.5 2.5 0 1 1 68 47.5Z"
    const val LETTERS =
        "M46 65H40L38 67V71L40 73H46M49 74L53 65H55L59 74M50.5 71H57.5M63 65H68L70 67V71L68 73H63Z"
    const val BARS = "M31 69H34M74 69H77"

    val HoleCenter = Offset(68f, 50f)

    /** 화면에 보일 때 여백을 잘라낸 창의 시작점과 크기. */
    const val CROP_START = 28f
    const val CROP_SIZE = 52f

    val Ink = Color(0xFFDCEAFA)
    val Sky = Color(0xFF71CEFF)
    val Mint = Color(0xFF50E4CF)
}

/** 첫 프레임을 0으로 둔 시각(ms)에 따른 실행 모션의 값. 모두 0…1이며 코어 배율만 예외다. */
internal object LaunchTimeline {
    const val DURATION_MS = 1100

    private val Emphasized = CubicBezierEasing(0.2f, 0f, 0f, 1f)
    private val Smooth = CubicBezierEasing(0.42f, 0f, 0.58f, 1f)

    private fun span(t: Float, from: Float, to: Float, easing: Easing): Float =
        easing.transform(((t - from) / (to - from)).coerceIn(0f, 1f))

    fun grid(t: Float) = span(t, 0f, 220f, Emphasized)
    fun frame(t: Float) = span(t, 150f, 620f, Emphasized)
    fun corner(t: Float) = span(t, 150f, 270f, Emphasized)
    fun ring(t: Float) = span(t, 320f, 620f, Emphasized)
    fun guide(t: Float) = span(t, 320f, 500f, Emphasized)
    fun coreAlpha(t: Float) = span(t, 440f, 530f, Smooth)
    fun coreScale(t: Float): Float = if (t < 530f) {
        0.6f + 0.75f * coreAlpha(t)
    } else {
        1.35f - 0.35f * span(t, 530f, 620f, Smooth)
    }

    fun reveal(t: Float) = span(t, 520f, 820f, Emphasized)
    fun overlay(t: Float) = 1f - span(t, 820f, 1100f, Smooth)
}

/**
 * 콜드 런치에서 작업 화면 위에 한 번 겹치는 실행 모션.
 *
 * 시계 하나의 값을 그리기 단계에서만 읽어 재구성하지 않는다. 시스템 애니메이션 배율은 Compose 시계가 적용하며,
 * 재생 중에 0이 되면 다음 프레임에 끝난다. 화면 탭과 키 입력은 `MainActivity`가 먼저 받아 [onFinish]와 같은 일을 한다.
 */
@Composable
fun LaunchSplashOverlay(onFinish: () -> Unit, modifier: Modifier = Modifier) {
    val finish by rememberUpdatedState(onFinish)
    val clock = remember { Animatable(0f) }
    LaunchedEffect(clock) {
        val end = LaunchTimeline.DURATION_MS
        clock.animateTo(end.toFloat(), tween(end, easing = LinearEasing))
        finish()
    }
    BackHandler { finish() }

    val measurer = rememberTextMeasurer(cacheSize = 1)
    val shapes = remember { MarkShapes() }
    val description = stringResource(R.string.launch_motion)
    val skip = stringResource(R.string.launch_skip)
    Spacer(
        modifier
            .fillMaxSize()
            .graphicsLayer { alpha = LaunchTimeline.overlay(clock.value) }
            .semantics {
                contentDescription = description
                onClick(skip) {
                    finish()
                    true
                }
            }
            // 떠 있는 마우스나 펜이 가려진 작업 화면에 반응하지 않게 한다.
            .pointerInput(Unit) {
                awaitPointerEventScope {
                    while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
                }
            }
            .drawWithCache { launchFrame(shapes, measurer.measure("dodoCAD", Wordmark)) { clock.value } },
    )
}

private val Canvas = Color(0xFF0F141B)
private val Wordmark =
    TextStyle(color = BrandMark.Ink, fontSize = 32.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.04).em)

/** 재생하는 동안 다시 만들지 않는 마크 경로. */
private class MarkShapes {
    val frame = Contour(BrandMark.FRAME)
    val ring = Contour(BrandMark.RING)
    val corner = path(BrandMark.CORNER)
    val guide = path(BrandMark.GUIDE)
    val core = path(BrandMark.CORE)
    val letters = path(BrandMark.LETTERS)
    val bars = path(BrandMark.BARS)

    /** 앞에서부터 일부만 그릴 수 있는 단일 윤곽. */
    class Contour(data: String) {
        private val whole = path(data)
        private val drawn = Path()
        private val measure = PathMeasure().apply { setPath(whole, false) }

        fun upTo(fraction: Float): Path {
            if (fraction >= 1f) return whole
            drawn.reset()
            measure.getSegment(0f, measure.length * fraction, drawn, true)
            return drawn
        }
    }

    private companion object {
        fun path(data: String): Path = PathParser().parsePathString(data).toPath()
    }
}

private fun CacheDrawScope.launchFrame(shapes: MarkShapes, wordmark: TextLayoutResult, time: () -> Float): DrawResult {
    val cell = 24.dp.toPx()
    val hairline = 1.dp.toPx()
    val slide = 4.dp.toPx()
    val center = Offset(size.width / 2, size.height / 2)
    // 격자는 중앙 축에서 양쪽으로 펼친다.
    val grid = Path().apply {
        for (i in 1..(center.x / cell).toInt()) {
            for (x in floatArrayOf(center.x - i * cell, center.x + i * cell)) {
                moveTo(x, 0f)
                lineTo(x, size.height)
            }
        }
        for (i in 1..(center.y / cell).toInt()) {
            for (y in floatArrayOf(center.y - i * cell, center.y + i * cell)) {
                moveTo(0f, y)
                lineTo(size.width, y)
            }
        }
    }

    // 좁거나 낮은 창에서는 사방에 24dp를 남기고 마크와 글자를 함께 줄인다.
    val mark = 160.dp.toPx()
    val width = maxOf(mark, wordmark.size.width.toFloat())
    val height = mark + wordmark.size.height
    val margin = 48.dp.toPx()
    val fit = min(1f, min((size.width - margin) / width, (size.height - margin) / height)).coerceAtLeast(0f)

    return onDrawBehind {
        val t = time()
        drawRect(Canvas)
        val lit = LaunchTimeline.grid(t)
        drawPath(grid, BrandMark.Sky, alpha = 0.07f * lit, style = Stroke(hairline))
        val axis = 0.31f * lit
        drawLine(BrandMark.Sky, Offset(center.x, 0f), Offset(center.x, size.height), hairline, alpha = axis)
        drawLine(BrandMark.Sky, Offset(0f, center.y), Offset(size.width, center.y), hairline, alpha = axis)

        scale(fit, center) {
            val top = center.y - height / 2
            withTransform({
                translate(center.x - mark / 2, top)
                scale(mark / BrandMark.CROP_SIZE, mark / BrandMark.CROP_SIZE, Offset.Zero)
                translate(-BrandMark.CROP_START, -BrandMark.CROP_START)
            }) { drawMark(shapes, t) }

            val shown = LaunchTimeline.reveal(t)
            drawText(
                wordmark,
                topLeft = Offset(center.x - wordmark.size.width / 2f, top + mark + slide * (1f - shown)),
                alpha = shown,
            )
        }
    }
}

private val FrameStroke = markStroke(5f)
private val GuideStroke = markStroke(1.5f)
private val RingStroke = markStroke(4.5f)
private val LetterStroke = markStroke(2.6f)
private val BarStroke = markStroke(2f)

private fun markStroke(width: Float) = Stroke(width, join = StrokeJoin.Round)

private fun DrawScope.drawMark(shapes: MarkShapes, t: Float) {
    val frame = LaunchTimeline.frame(t)
    if (frame > 0f) drawPath(shapes.frame.upTo(frame), BrandMark.Ink, style = FrameStroke)
    drawPath(shapes.corner, BrandMark.Sky, alpha = LaunchTimeline.corner(t))
    drawPath(shapes.guide, BrandMark.Sky, alpha = LaunchTimeline.guide(t), style = GuideStroke)
    val ring = LaunchTimeline.ring(t)
    if (ring > 0f) drawPath(shapes.ring.upTo(ring), BrandMark.Mint, style = RingStroke)
    scale(LaunchTimeline.coreScale(t), BrandMark.HoleCenter) {
        drawPath(shapes.core, BrandMark.Mint, alpha = LaunchTimeline.coreAlpha(t))
    }
    val shown = LaunchTimeline.reveal(t)
    translate(top = 4f * (1f - shown)) {
        drawPath(shapes.letters, BrandMark.Ink, alpha = shown, style = LetterStroke)
        drawPath(shapes.bars, BrandMark.Sky, alpha = shown, style = BarStroke)
    }
}
