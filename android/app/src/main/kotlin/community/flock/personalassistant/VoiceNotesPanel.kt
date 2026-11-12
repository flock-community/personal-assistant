package community.flock.personalassistant

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.os.SystemClock
import android.view.View
import android.widget.Button
import android.widget.Chronometer
import android.widget.TextView

/**
 * The Voice notes view (ADR 0034, ADR 0038): the state of the recorder, the voice notes that wait, and those the user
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

    init {
        Hud.header(activity.findViewById(R.id.voice_header))
        activity.findViewById<View>(R.id.brand_mark).background = Hud.BrandMark(activity)
        showName()
        Hud.button(primary, Hud.Button.Primary)
        Hud.button(discard, Hud.Button.Danger)
        Hud.button(activity.findViewById(R.id.retry_refused), Hud.Button.Plain)
        Hud.button(activity.findViewById(R.id.delete_refused), Hud.Button.Danger)
        Hud.button(activity.findViewById(R.id.retry_untranscribed), Hud.Button.Plain)
        Hud.button(activity.findViewById(R.id.delete_untranscribed), Hud.Button.Danger)
        Hud.frame(unlocked)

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
        status.setTextColor(Hud.color(activity, if (reactor.state == ReactorView.State.Offline) R.attr.hudDanger else R.attr.hudCaption))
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

        val queue = activity.voiceNoteQueue()
        val count = queue.waiting().size
        waiting.text =
            if (count == 0) activity.getString(R.string.waiting_none) else activity.resources.getQuantityString(R.plurals.waiting, count, count)
        // Amber, dashed: a capture the backend has not taken yet, as in the web client.
        if (count == 0) {
            waiting.background = null
            waiting.setTextColor(Hud.color(activity, R.attr.hudMuted))
        } else {
            Hud.pendingChip(waiting)
            waiting.setTextColor(Hud.color(activity, R.attr.hudPending))
        }
        notice.text = when {
            Settings.address(activity) != null -> ""
            locked -> activity.getString(R.string.address_missing)
            else -> activity.getString(R.string.address_missing_short)
        }
        notice.visibility = if (notice.text.isEmpty()) View.GONE else View.VISIBLE
        unlocked.visibility = if (locked) View.GONE else View.VISIBLE
        val refusedNotes = queue.refused().size
        refused.visibility = if (refusedNotes > 0) View.VISIBLE else View.GONE
        refusedCount.text = activity.resources.getQuantityString(R.plurals.refused, refusedNotes, refusedNotes)
        val setAside = queue.untranscribed().size
        untranscribed.visibility = if (setAside > 0) View.VISIBLE else View.GONE
        untranscribedCount.text = activity.resources.getQuantityString(R.plurals.untranscribed, setAside, setAside)
    }

    /** "Milo // Voice notes", as the client's header reads "Milo // Session": the name the client last told. */
    fun showName() {
        val name = Settings.assistantName(activity) ?: activity.getString(R.string.assistant_name_default)
        val slashes = android.text.SpannableString("//").apply {
            setSpan(android.text.style.ForegroundColorSpan(Hud.color(activity, R.attr.hudAccent)), 0, length, 0)
        }
        headerName.text = android.text.TextUtils.concat("$name ", slashes, " ${activity.getString(R.string.brand_detail)}")
    }

    fun stopTimer() = timer.stop()
}
