package community.flock.personalassistant

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.os.SystemClock
import android.util.AttributeSet
import android.view.View
import kotlin.math.PI
import kotlin.math.min
import kotlin.math.sin

/**
 * The arc reactor of the web client (client/src/ui/Reactor.tsx), drawn on a canvas in the same units: a box of 200
 * around the centre. A state only changes how fast the rings turn, so a change never makes a ring jump. Decoration:
 * the state is said in words under it.
 */
class ReactorView @JvmOverloads constructor(context: Context, attrs: AttributeSet? = null) : View(context, attrs) {
    enum class State(val rate: Float) {
        /** Ready, or a voice note just saved. */
        Standby(2f),

        /** Recording: the scan turns, and the rings turn faster, as the web's "listening". */
        Listening(2.6f),

        /** The phone transcribes: the web's "thinking", the fastest the rings turn. */
        Thinking(4f),

        /** No microphone, or the recording failed: red, slow, and the core flickers, as the web's "offline". */
        Offline(0.15f),
    }

    var state: State = State.Standby
        set(value) {
            if (field == value) return
            field = value
            invalidate()
        }

    /** The colours of the client's look; a new one is drawn from the next frame on. */
    var palette: Palette = Palette.Default
        set(value) {
            field = value
            invalidate()
        }

    private val reactor get() = palette[Role.Reactor]
    private val light get() = palette[Role.Light]
    private val danger get() = palette[Role.Danger]
    private val core get() = palette[Role.Core]
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val glow = Paint(Paint.ANTI_ALIAS_FLAG)
    private val box = RectF()
    private val triangle = Path().apply {
        moveTo(0f, -31f)
        lineTo(26.8f, 15.5f)
        lineTo(-26.8f, 15.5f)
        close()
    }

    /** Seconds of turning at rate 1: each frame adds its time at the state's rate. */
    private var phase = 0.0
    private var last = 0L

    private val still: Boolean get() = !ValueAnimator.areAnimatorsEnabled()

    override fun onDraw(canvas: Canvas) {
        val now = SystemClock.uptimeMillis()
        if (last != 0L) phase += (now - last).coerceAtMost(100) / 1000.0 * state.rate
        last = now
        val t = if (still) 0.0 else phase
        val wall = if (still) 0.0 else now / 1000.0
        // The rings, and the light of the halo and the core: one colour in Jarvis, two in Gilded and Catppuccin Mocha.
        val color = if (state == State.Offline) danger else reactor
        val glowColor = if (state == State.Offline) danger else light

        val scale = min(width, height) / 200f
        canvas.save()
        canvas.translate(width / 2f, height / 2f)
        canvas.scale(scale, scale)

        // The halo breathes on a five second wave.
        val breath = (sin(wall * 2 * PI / 5) + 1) / 2
        glow.shader = RadialGradient(
            0f, 0f, 99f,
            intArrayOf(Hud.mix(glowColor, 50), Hud.mix(glowColor, 14), Color.TRANSPARENT),
            floatArrayOf(0f, 0.4f, 1f),
            Shader.TileMode.CLAMP,
        )
        glow.alpha = ((0.65 + 0.35 * breath) * 255).toInt()
        canvas.drawCircle(0f, 0f, 99f, glow)

        ring(canvas, color, 35, 0.6f)
        canvas.drawCircle(0f, 0f, 93f, stroke)

        turned(canvas, t, 80.0) {
            for (i in 0 until 72) {
                val major = i % 6 == 0
                ring(canvas, color, if (major) 90 else 45, if (major) 1.4f else 0.8f)
                canvas.save()
                canvas.rotate(i * 5f)
                canvas.drawLine(0f, -88f, 0f, if (major) -79f else -84f, stroke)
                canvas.restore()
            }
        }

        turned(canvas, t, -40.0) {
            ring(canvas, color, 80, 5f)
            arcs(canvas, 72f, floatArrayOf(58f, 12f, 22f, 12f, 74f, 12f, 34f, 12f, 58f, 66f))
        }

        if (state == State.Listening || state == State.Thinking) {
            turned(canvas, t, 7.0) {
                ring(canvas, color, 30, 9f)
                arcs(canvas, 84f, floatArrayOf(34f, 326f))
            }
        }

        turned(canvas, t, 26.0) {
            ring(canvas, color, 60, 3f)
            arcs(canvas, 61f, FloatArray(120) { if (it % 2 == 0) 2f else 4f })
        }

        turned(canvas, t, 120.0) {
            for (i in 0 until 10) {
                canvas.save()
                canvas.rotate(i * 36f)
                box.set(-7f, -55f, 7f, -40f)
                fill.color = Hud.mix(color, 20)
                canvas.drawRoundRect(box, 1.5f, 1.5f, fill)
                ring(canvas, color, 75, 0.9f)
                canvas.drawRoundRect(box, 1.5f, 1.5f, stroke)
                canvas.restore()
            }
        }

        ring(canvas, color, 90, 1.5f)
        canvas.drawCircle(0f, 0f, 38f, stroke)

        turned(canvas, t, -60.0) {
            ring(canvas, color, 70, 2f)
            canvas.drawPath(triangle, stroke)
        }

        // The core breathes, and flickers while offline.
        val coreScale = if (state == State.Offline) 1f else (0.94 + 0.1 * breath).toFloat()
        val coreAlpha = if (state == State.Offline) flicker(wall) else (0.85 + 0.15 * breath).toFloat()
        canvas.save()
        canvas.scale(coreScale, coreScale)
        glow.shader = RadialGradient(
            0f, 0f, 32f,
            intArrayOf(core, Hud.mix(glowColor, 95), Color.TRANSPARENT),
            floatArrayOf(0f, 0.38f, 1f),
            Shader.TileMode.CLAMP,
        )
        glow.alpha = (coreAlpha * 255).toInt()
        canvas.drawCircle(0f, 0f, 32f, glow)
        fill.color = core
        fill.alpha = (coreAlpha * 0.95f * 255).toInt()
        canvas.drawCircle(0f, 0f, 10f, fill)
        canvas.restore()

        canvas.restore()
        if (!still && isShown) postInvalidateOnAnimation()
    }

    override fun onVisibilityChanged(changedView: View, visibility: Int) {
        super.onVisibilityChanged(changedView, visibility)
        last = 0L
        if (visibility == VISIBLE) invalidate()
    }

    private fun ring(canvas: Canvas, color: Int, opacity: Int, width: Float) {
        stroke.color = Hud.mix(color, opacity)
        stroke.strokeWidth = width
    }

    /** One turn in [period] seconds at rate 1; a negative period turns the other way. */
    private inline fun turned(canvas: Canvas, t: Double, period: Double, draw: () -> Unit) {
        canvas.save()
        canvas.rotate((t / period * 360 % 360).toFloat())
        draw()
        canvas.restore()
    }

    /** A dashed circle of radius [r], the dashes in degrees, as the web's `pathLength={360}` dasharray. */
    private fun arcs(canvas: Canvas, r: Float, dashes: FloatArray) {
        box.set(-r, -r, r, r)
        var angle = 0f
        dashes.forEachIndexed { i, length ->
            if (i % 2 == 0) canvas.drawArc(box, angle, length, false, stroke)
            angle += length
        }
    }

    /** The web's `flicker` keyframes, three seconds long and stepped. */
    private fun flicker(seconds: Double): Float {
        val at = seconds % 3 / 3
        return when {
            at < 0.08 -> 0.35f
            at < 0.12 -> 0.8f
            at < 0.60 -> 0.25f
            else -> 0.5f
        }
    }
}
