package community.flock.personalassistant

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.Chronometer
import android.widget.TextView

/**
 * The Voice notes view (ADR 0056, ADR 0044): the state of the recorder, the voice notes that wait, and those the user
 * must act on. Over the lock screen it shows the state and a count, and nothing the user said.
 */
class VoiceNotesPanel(private val activity: Activity, private val onRecord: () -> Unit, private val changed: () -> Unit) {
    val view: View = activity.findViewById(R.id.voice_notes)
    val reactor: ReactorView = activity.findViewById(R.id.reactor)
    private val status: TextView = activity.findViewById(R.id.status)
    private val timer: Chronometer = activity.findViewById(R.id.timer)
    private val hint: TextView = activity.findViewById(R.id.hint)
    private val primary: Button = activity.findViewById(R.id.primary)
    private val discard: Button = activity.findViewById(R.id.discard)
    private val waiting: TextView = activity.findViewById(R.id.waiting)
    private val notice: TextView = activity.findViewById(R.id.notice)
    private val unlocked: View = activity.findViewById(R.id.unlocked)
    private val refused: View = activity.findViewById(R.id.refused)
    private val refusedCount: TextView = activity.findViewById(R.id.refused_count)
    private val untranscribed: View = activity.findViewById(R.id.untranscribed)
    private val untranscribedCount: TextView = activity.findViewById(R.id.untranscribed_count)
    private val headerName: TextView = activity.findViewById(R.id.header_name)
    private val header: View = activity.findViewById(R.id.voice_header)

    /** The client's look, which the view was last painted in. */
    private var palette = Palette.Default

    init {
        view.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> placeReactor() }

        primary.setOnClickListener { onRecord() }
        discard.setOnClickListener { RecordingService.discard(activity) }
        activity.findViewById<Button>(R.id.retry_refused).setOnClickListener {
            activity.voiceNoteQueue().retryRefused()
            Uploads.schedule(activity)
            changed()
        }
        activity.findViewById<Button>(R.id.delete_refused).setOnClickListener {
            activity.voiceNoteQueue().deleteRefused()
            changed()
        }
        activity.findViewById<Button>(R.id.retry_untranscribed).setOnClickListener {
            activity.voiceNoteQueue().retryUntranscribed()
            Uploads.schedule(activity)
            changed()
        }
        activity.findViewById<Button>(R.id.delete_untranscribed).setOnClickListener {
            activity.voiceNoteQueue().deleteUntranscribed()
            changed()
        }
        // The client only sends the name when it changes: the stored one, or the default, shows from the start.
        showName()
    }

    /** Paints the view in [palette], as it is. The texts take their colours from the screen (Hud.text). */
    fun paint(palette: Palette) {
        this.palette = palette
        Hud.header(header, palette)
        activity.findViewById<View>(R.id.brand_mark).background = Hud.BrandMark(activity, palette)
        Hud.button(primary, Hud.Button.Primary, palette)
        Hud.button(discard, Hud.Button.Danger, palette)
        Hud.button(activity.findViewById(R.id.retry_refused), Hud.Button.Plain, palette)
        Hud.button(activity.findViewById(R.id.delete_refused), Hud.Button.Danger, palette)
        Hud.button(activity.findViewById(R.id.retry_untranscribed), Hud.Button.Plain, palette)
        Hud.button(activity.findViewById(R.id.delete_untranscribed), Hud.Button.Danger, palette)
        Hud.frame(unlocked, palette)
        reactor.palette = palette
    }

    /**
     * The reactor where, and in the size, the client's cold open draws it, so it stays put between the client and this
     * view. The client says where ([alignTo]); the view fills what the WebView fills, and a CSS pixel is a dp. What the
     * client said holds for the screen it measured: after a fold or a turn, and before the client has said anything,
     * as over the lock screen, the reactor takes a place of its own.
     */
    private fun placeReactor() {
        val width = view.width
        val height = view.height
        if (width == 0 || height == 0) return
        val dp = activity.resources.displayMetrics.density
        val told = clientReactor?.takeIf { it.width == width && it.height == height }?.place
        val large = width >= 768 * dp && height >= 720 * dp
        val own = if (large) minOf(height * 0.36f, 320 * dp) else minOf(height * 0.22f, 240 * dp, width * 0.6f)
        val size = (told?.let { it.size * dp } ?: own).toInt()
        val margin = told?.let { (it.top * dp - header.height).toInt().coerceAtLeast((8 * dp).toInt()) } ?: (32 * dp).toInt()
        val params = reactor.layoutParams as ViewGroup.MarginLayoutParams
        if (params.width == size && params.height == size && params.topMargin == margin) return
        params.width = size
        params.height = size
        params.topMargin = margin
        reactor.post { reactor.layoutParams = params }
    }

    /**
     * Where the client draws the reactor of its cold open, on a screen of [width] by [height]. Null: the client shows
     * no cold open, and the reactor stays where it was.
     */
    fun alignTo(place: ReactorPlace?, width: Int, height: Int) {
        if (place != null) clientReactor = Placed(place, width, height)
        placeReactor()
    }

    fun show(locked: Boolean) {
        val state = Recording.state
        val allowed = activity.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        val active = state is Recording.State.Active
        val transcribing = state is Recording.State.Transcribing

        reactor.state = when {
            active -> ReactorView.State.Listening
            transcribing -> ReactorView.State.Thinking
            !allowed || state is Recording.State.Failed -> ReactorView.State.Offline
            else -> ReactorView.State.Standby
        }
        status.setTextColor(palette[if (reactor.state == ReactorView.State.Offline) Role.Danger else Role.Caption])
        status.setText(
            when {
                active -> R.string.recording
                transcribing -> R.string.transcribing
                !allowed -> R.string.needs_microphone
                state is Recording.State.Saved -> R.string.saved
                state is Recording.State.Discarded -> R.string.discarded
                state is Recording.State.Failed -> R.string.could_not_record
                else -> R.string.idle
            },
        )
        hint.text = when {
            active -> activity.getString(R.string.recording_hint)
            transcribing -> activity.getString(R.string.transcribing_hint)
            !allowed -> activity.getString(R.string.needs_microphone_hint)
            state is Recording.State.Saved -> activity.getString(R.string.saved_hint)
            state is Recording.State.Failed -> ""
            else -> activity.getString(R.string.idle_hint)
        }
        if (state is Recording.State.Active) {
            timer.base = state.startedAt
            timer.start()
        } else {
            timer.stop()
            timer.base = SystemClock.elapsedRealtime()
        }
        timer.visibility = if (active) View.VISIBLE else View.GONE
        primary.setText(
            when {
                active -> R.string.stop
                allowed -> R.string.record
                else -> R.string.allow_microphone
            },
        )
        // The service records again once it has transcribed: a press meanwhile would do nothing.
        primary.isEnabled = !transcribing
        primary.alpha = if (transcribing) 0.4f else 1f
        discard.visibility = if (active) View.VISIBLE else View.INVISIBLE

        val counts = activity.voiceNoteQueue().counts()
        val count = counts.waiting
        waiting.text =
            if (count == 0) activity.getString(R.string.waiting_none) else activity.resources.getQuantityString(R.plurals.waiting, count, count)
        // Amber, dashed: a capture the backend has not taken yet, as in the web client.
        if (count == 0) {
            waiting.background = null
            waiting.setTextColor(palette[Role.Muted])
        } else {
            Hud.pendingChip(waiting, palette)
            waiting.setTextColor(palette[Role.Pending])
        }
        notice.text = when {
            Settings.address(activity) != null -> ""
            locked -> activity.getString(R.string.address_missing)
            else -> activity.getString(R.string.address_missing_short)
        }
        notice.visibility = if (notice.text.isEmpty()) View.GONE else View.VISIBLE
        val refusedNotes = counts.refused
        refused.visibility = if (refusedNotes > 0) View.VISIBLE else View.GONE
        refusedCount.text = activity.resources.getQuantityString(R.plurals.refused, refusedNotes, refusedNotes)
        val setAside = counts.untranscribed
        untranscribed.visibility = if (setAside > 0) View.VISIBLE else View.GONE
        untranscribedCount.text = activity.resources.getQuantityString(R.plurals.untranscribed, setAside, setAside)
        (untranscribed.layoutParams as ViewGroup.MarginLayoutParams).topMargin =
            if (refusedNotes > 0) (20 * activity.resources.displayMetrics.density).toInt() else 0
        unlocked.visibility = if (locked || refusedNotes + setAside == 0) View.GONE else View.VISIBLE
    }

    /** The name the client last told, over the title, as the client's header reads it. */
    fun showName() {
        headerName.text = Settings.assistantName(activity) ?: activity.getString(R.string.assistant_name_default)
    }

    fun stopTimer() = timer.stop()

    private data class Placed(val place: ReactorPlace, val width: Int, val height: Int)

    private companion object {
        /** Where the client's cold open last drew its reactor, and on what screen; kept while the app runs. */
        var clientReactor: Placed? = null
    }
}
