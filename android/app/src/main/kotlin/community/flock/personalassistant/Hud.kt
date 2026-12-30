package community.flock.personalassistant

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.DashPathEffect
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.Shader
import android.graphics.drawable.Drawable
import android.graphics.drawable.StateListDrawable
import android.util.TypedValue
import android.view.View
import android.view.ViewGroup
import android.widget.EditText
import android.widget.TextView

/**
 * The look of the Progressive Web App's HUD (client/src/ui/app.css), drawn for Android: bevelled panels and controls,
 * and the grid the HUD floats in. The shapes are here; the colours are the client's own, from the [Palette] it sent.
 * Every function paints a view again, so a new palette takes the screen as it is. Amber means a voice note waits, red
 * means danger, as in the web client.
 */
object Hud {
    /**
     * Gives every text under [root] the colour of its role. A text names its role in its tag, which its style or the
     * layout sets (themes.xml): the key of a [Role]. The state word under the reactor also takes its glow.
     */
    fun text(root: View, palette: Palette) {
        if (root is TextView) {
            Role.of(root.tag as? String)?.let { role ->
                root.setTextColor(palette[role])
                if (role == Role.Caption) root.setShadowLayer(12f, 0f, 0f, palette[Role.Glow])
            }
        }
        if (root is ViewGroup) for (index in 0 until root.childCount) text(root.getChildAt(index), palette)
    }

    /** `color-mix(in oklab, color p%, transparent)`, near enough: the colour at that opacity. */
    fun mix(color: Int, percent: Int): Int = Color.argb(Color.alpha(color) * percent / 100, Color.red(color), Color.green(color), Color.blue(color))

    fun dp(context: Context, value: Float): Float =
        TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, value, context.resources.displayMetrics)

    enum class Button { Plain, Primary, Danger, Quiet }

    /** `.hud-button` and its variants: a bevel cut of 6dp, and a brighter edge while pressed (the web's hover). */
    fun button(view: View, kind: Button, palette: Palette) {
        val c = view.context
        val accent = palette[Role.Accent]
        val line = palette[Role.Line]
        val danger = palette[Role.Danger]
        val cut = dp(c, 6f)
        fun bevel(fill: Int, stroke: Int) = Bevel(cut, fill, stroke, dp(c, 1f))
        val (rest, pressed) = when (kind) {
            Button.Plain -> bevel(mix(accent, 6), line) to bevel(mix(accent, 14), accent)
            Button.Primary -> bevel(accent, accent) to bevel(palette[Role.AccentStrong], palette[Role.AccentStrong])
            Button.Danger -> bevel(mix(danger, 8), mix(danger, 60)) to bevel(mix(danger, 18), danger)
            Button.Quiet -> bevel(Color.TRANSPARENT, Color.TRANSPARENT) to bevel(mix(accent, 8), palette[Role.LineSoft])
        }
        view.background = StateListDrawable().apply {
            addState(intArrayOf(android.R.attr.state_pressed), pressed)
            addState(intArrayOf(android.R.attr.state_selected), pressed)
            addState(intArrayOf(android.R.attr.state_focused), pressed)
            addState(intArrayOf(), rest)
        }
        view.stateListAnimator = null
    }

    /** `.hud-input`: a 4dp cut, the accent edge while focused. */
    fun input(view: EditText, palette: Palette) {
        val c = view.context
        view.setHintTextColor(palette[Role.Muted])
        view.highlightColor = palette[Role.Line]
        val fill = mix(palette[Role.Page], 70)
        val width = dp(c, 1f)
        val cut = dp(c, 4f)
        val pad = dp(c, 10f).toInt()
        view.background = StateListDrawable().apply {
            addState(intArrayOf(android.R.attr.state_focused), Bevel(cut, fill, palette[Role.Accent], width * 2))
            addState(intArrayOf(), Bevel(cut, fill, palette[Role.Line], width))
        }
        view.setPadding(pad, pad, pad, pad)
    }

    /** `.hud-frame`: a panel with a 10dp cut, its cut corners drawn brighter than its border. */
    fun frame(view: View, palette: Palette) {
        val c = view.context
        val panel = palette[Role.Panel]
        view.background = Bevel(
            cut = dp(c, 10f),
            fill = mix(panel, 94),
            stroke = palette[Role.Line],
            strokeWidth = dp(c, 1f),
            corners = palette[Role.Frame],
            fillBottom = mix(panel, 72),
        )
    }

    /** `.hud-header`: the chrome over the grid, with a rule along its bottom. */
    fun header(view: View, palette: Palette) {
        val c = view.context
        val line = dp(c, 1f).toInt()
        view.background = android.graphics.drawable.LayerDrawable(
            arrayOf(
                android.graphics.drawable.ColorDrawable(palette[Role.Line]),
                android.graphics.drawable.ColorDrawable(palette[Role.Chrome]),
            ),
        ).apply { setLayerInset(1, 0, 0, 0, line) }
    }

    /**
     * `.brand-mark`: the assistant's light in its rings, as the client's header shows it where the reactor is left out.
     * A ring of the line colour, the core's light inside, a band of the page and a second ring, and a glow around it.
     * The glow is drawn in the drawable's bounds: the mark is [glowWidth] smaller than them on every side.
     */
    class BrandMark(context: Context, palette: Palette) : Drawable() {
        private val page = palette[Role.Page]
        private val line = palette[Role.Line]
        private val core = palette[Role.Core]
        private val light = palette[Role.Light]
        private val glow = palette[Role.Glow]
        private val px = dp(context, 1f)
        private val glowWidth = dp(context, 8f)
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val lightPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val glowPaint = Paint(Paint.ANTI_ALIAS_FLAG)

        override fun onBoundsChange(bounds: Rect) {
            val cx = bounds.exactCenterX()
            val cy = bounds.exactCenterY()
            val r = minOf(bounds.width(), bounds.height()) / 2f - glowWidth
            if (r <= 0) return
            // radial-gradient(circle, core 0 14%, light 20%, transparent 46%) over the box inside the border: its
            // 100% is the farthest corner of that box.
            val reach = (r - px) * Math.sqrt(2.0).toFloat()
            lightPaint.shader = RadialGradient(
                cx, cy, reach,
                intArrayOf(core, core, light, Color.TRANSPARENT),
                floatArrayOf(0f, 0.14f, 0.20f, 0.46f),
                Shader.TileMode.CLAMP,
            )
            // box-shadow: 0 0 14px glow, outside the circle.
            val outer = r + glowWidth
            glowPaint.shader = RadialGradient(
                cx, cy, outer,
                intArrayOf(Color.TRANSPARENT, glow, Color.TRANSPARENT),
                floatArrayOf(0f, r / outer, 1f),
                Shader.TileMode.CLAMP,
            )
        }

        override fun draw(canvas: Canvas) {
            val cx = bounds.exactCenterX()
            val cy = bounds.exactCenterY()
            val r = minOf(bounds.width(), bounds.height()) / 2f - glowWidth
            canvas.drawCircle(cx, cy, r + glowWidth, glowPaint)
            canvas.drawCircle(cx, cy, r - px, lightPaint)
            // inset 0 0 0 5px page, then inset 0 0 0 6px line: a band of the page, and a 1px ring inside it.
            paint.style = Paint.Style.STROKE
            paint.color = page
            paint.strokeWidth = 5 * px
            canvas.drawCircle(cx, cy, r - px - 2.5f * px, paint)
            paint.color = line
            paint.strokeWidth = px
            canvas.drawCircle(cx, cy, r - px - 5.5f * px, paint)
            // border: 1px solid line.
            canvas.drawCircle(cx, cy, r - px / 2, paint)
        }

        override fun setAlpha(alpha: Int) = Unit

        override fun setColorFilter(colorFilter: ColorFilter?) = Unit

        @Deprecated("Deprecated in Java")
        override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
    }

    /** `.hud-chip-pending`: a dashed amber chip. */
    fun pendingChip(view: View, palette: Palette) {
        val c = view.context
        val pending = palette[Role.Pending]
        view.background = Bevel(dp(c, 4f), mix(pending, 8), pending, dp(c, 1f), dashed = dp(c, 4f))
    }

    /** A shape cut at 45° on all four corners, as `clip-path` cuts every HUD panel and control. */
    class Bevel(
        private val cut: Float,
        private val fill: Int,
        private val stroke: Int,
        private val strokeWidth: Float,
        private val corners: Int? = null,
        private val fillBottom: Int? = null,
        dashed: Float? = null,
    ) : Drawable() {
        private val path = Path()
        private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL; color = fill }
        private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            color = stroke
            strokeWidth = this@Bevel.strokeWidth
            if (dashed != null) pathEffect = DashPathEffect(floatArrayOf(dashed, dashed / 1.5f), 0f)
        }
        private val cornerPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = this@Bevel.strokeWidth * 1.5f
            strokeCap = Paint.Cap.SQUARE
        }

        override fun onBoundsChange(bounds: Rect) {
            val inset = strokeWidth / 2
            val l = bounds.left + inset
            val t = bounds.top + inset
            val r = bounds.right - inset
            val b = bounds.bottom - inset
            path.reset()
            path.moveTo(l + cut, t)
            path.lineTo(r - cut, t)
            path.lineTo(r, t + cut)
            path.lineTo(r, b - cut)
            path.lineTo(r - cut, b)
            path.lineTo(l + cut, b)
            path.lineTo(l, b - cut)
            path.lineTo(l, t + cut)
            path.close()
            if (fillBottom != null) {
                fillPaint.shader = LinearGradient(0f, t, 0f, b, fill, fillBottom, Shader.TileMode.CLAMP)
            }
        }

        override fun draw(canvas: Canvas) {
            canvas.drawPath(path, fillPaint)
            if (Color.alpha(stroke) > 0) canvas.drawPath(path, strokePaint)
            val corner = corners ?: return
            cornerPaint.color = corner
            val inset = strokeWidth / 2
            val l = bounds.left + inset
            val t = bounds.top + inset
            val r = bounds.right - inset
            val b = bounds.bottom - inset
            canvas.drawLine(l, t + cut, l + cut, t, cornerPaint)
            canvas.drawLine(r - cut, t, r, t + cut, cornerPaint)
            canvas.drawLine(r, b - cut, r - cut, b, cornerPaint)
            canvas.drawLine(l + cut, b, l, b - cut, cornerPaint)
        }

        override fun setAlpha(alpha: Int) {
            fillPaint.alpha = alpha
            strokePaint.alpha = alpha
        }

        override fun setColorFilter(colorFilter: ColorFilter?) {
            fillPaint.colorFilter = colorFilter
            strokePaint.colorFilter = colorFilter
        }

        @Deprecated("Deprecated in Java")
        override fun getOpacity(): Int = PixelFormat.TRANSLUCENT
    }

    /**
     * The room the HUD floats in (`.app` and `.hud-backdrop`): the page, an accent glow from above, a 48dp grid that
     * fades out toward the edges, and a vignette. Still, unlike the web's sweep: this screen shows over the lock screen.
     */
    class Backdrop(context: Context, palette: Palette) : Drawable() {
        private val page = palette[Role.Page]
        private val accent = palette[Role.Accent]
        private val lineSoft = palette[Role.LineSoft]
        private val vignette = palette[Role.Vignette]
        private val step = dp(context, 48f)
        private val gridPaint = Paint().apply { color = lineSoft; strokeWidth = 1f }
        private val maskPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_IN) }
        private val glowPaint = Paint(Paint.ANTI_ALIAS_FLAG)
        private val vignettePaint = Paint(Paint.ANTI_ALIAS_FLAG)

        override fun onBoundsChange(bounds: Rect) {
            val w = bounds.width().toFloat()
            val h = bounds.height().toFloat()
            if (w <= 0 || h <= 0) return
            glowPaint.shader = RadialGradient(w / 2, -0.08f * h, maxOf(w * 0.8f, h * 0.5f), mix(accent, 13), Color.TRANSPARENT, Shader.TileMode.CLAMP)
            maskPaint.shader = RadialGradient(
                w / 2, h * 0.45f, maxOf(w * 0.75f, h * 0.7f),
                intArrayOf(Color.argb(140, 0, 0, 0), Color.argb(140, 0, 0, 0), Color.TRANSPARENT),
                floatArrayOf(0f, 0.2f, 0.85f),
                Shader.TileMode.CLAMP,
            )
            vignettePaint.shader = RadialGradient(
                w / 2, h / 2, maxOf(w, h) * 0.75f,
                intArrayOf(Color.TRANSPARENT, Color.TRANSPARENT, vignette),
                floatArrayOf(0f, 0.6f, 1f),
                Shader.TileMode.CLAMP,
            )
        }

        override fun draw(canvas: Canvas) {
            val b = bounds
            canvas.drawColor(page)
            canvas.drawRect(b, glowPaint)
            val layer = canvas.saveLayer(b.left.toFloat(), b.top.toFloat(), b.right.toFloat(), b.bottom.toFloat(), null)
            val centre = b.exactCenterX()
            var x = centre - (centre / step).toInt() * step
            while (x < b.right) {
                canvas.drawLine(x, b.top.toFloat(), x, b.bottom.toFloat(), gridPaint)
                x += step
            }
            var y = b.top.toFloat()
            while (y < b.bottom) {
                canvas.drawLine(b.left.toFloat(), y, b.right.toFloat(), y, gridPaint)
                y += step
            }
            canvas.drawRect(b, maskPaint)
            canvas.restoreToCount(layer)
            canvas.drawRect(b, vignettePaint)
        }

        override fun setAlpha(alpha: Int) = Unit

        override fun setColorFilter(colorFilter: ColorFilter?) = Unit

        @Deprecated("Deprecated in Java")
        override fun getOpacity(): Int = PixelFormat.OPAQUE
    }
}
