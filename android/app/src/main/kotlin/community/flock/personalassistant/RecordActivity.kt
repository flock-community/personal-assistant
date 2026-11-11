package community.flock.personalassistant

import android.Manifest
import android.app.Activity
import android.app.KeyguardManager
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.graphics.drawable.Drawable
import android.view.ContextThemeWrapper
import android.widget.Chronometer
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView

/**
 * The one screen. Opening the app from its icon shows it, and Record starts a recording. The side button's press and
 * hold, with this app as the digital assistant app, opens it with the assist action: that starts a recording, and the
 * next one stops and sends it, so the side button is a record button that works from sleep (ADR 0034). Over the lock screen it shows the state of the
 * recorder and a count, and nothing the user said; the address and the refused voice notes show only when unlocked.
 */
class RecordActivity : Activity() {
    private val main = Handler(Looper.getMainLooper())
    private val render: () -> Unit = { show() }
    private val leave = Runnable { if (locked() && !Recording.active) finish() }

    private lateinit var reactor: ReactorView
    private lateinit var status: TextView
    private lateinit var timer: Chronometer
    private lateinit var hint: TextView
    private lateinit var primary: Button
    private lateinit var discard: Button
    private lateinit var waiting: TextView
    private lateinit var notice: TextView
    private lateinit var unlocked: View
    private lateinit var refused: View
    private lateinit var refusedCount: TextView
    private lateinit var untranscribed: View
    private lateinit var untranscribedCount: TextView
    private lateinit var address: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        setTheme(Settings.theme(this).style)
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_record)
        val root = findViewById<View>(R.id.root)
        root.background = Hud.Backdrop(this)
        root.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }
        reactor = findViewById(R.id.reactor)
        status = findViewById(R.id.status)
        timer = findViewById(R.id.timer)
        hint = findViewById(R.id.hint)
        primary = findViewById(R.id.primary)
        discard = findViewById(R.id.discard)
        waiting = findViewById(R.id.waiting)
        notice = findViewById(R.id.notice)
        unlocked = findViewById(R.id.unlocked)
        refused = findViewById(R.id.refused)
        refusedCount = findViewById(R.id.refused_count)
        untranscribed = findViewById(R.id.untranscribed)
        untranscribedCount = findViewById(R.id.untranscribed_count)
        address = findViewById(R.id.address)

        Hud.button(primary, Hud.Button.Primary)
        Hud.button(discard, Hud.Button.Danger)
        Hud.button(findViewById(R.id.retry_refused), Hud.Button.Plain)
        Hud.button(findViewById(R.id.delete_refused), Hud.Button.Danger)
        Hud.button(findViewById(R.id.save_address), Hud.Button.Plain)
        Hud.button(findViewById(R.id.retry_untranscribed), Hud.Button.Plain)
        Hud.button(findViewById(R.id.delete_untranscribed), Hud.Button.Danger)
        Hud.button(findViewById(R.id.download_pack), Hud.Button.Plain)
        Hud.input(address)
        Hud.frame(unlocked)
        showThemes()
        showTranscription()

        primary.setOnClickListener { toggle() }
        discard.setOnClickListener { RecordingService.discard(this) }
        findViewById<Button>(R.id.retry_refused).setOnClickListener {
            voiceNoteQueue().retryRefused()
            Uploads.schedule(this)
            show()
        }
        findViewById<Button>(R.id.delete_refused).setOnClickListener {
            voiceNoteQueue().deleteRefused()
            show()
        }
        findViewById<Button>(R.id.save_address).setOnClickListener { saveAddress() }
        findViewById<Button>(R.id.retry_untranscribed).setOnClickListener {
            voiceNoteQueue().retryUntranscribed()
            Uploads.schedule(this)
            show()
        }
        findViewById<Button>(R.id.delete_untranscribed).setOnClickListener {
            voiceNoteQueue().deleteUntranscribed()
            show()
        }
        findViewById<Button>(R.id.download_pack).setOnClickListener {
            it.isEnabled = false
            SpeechPacks.download(this, Settings.language(this)) { showTranscription() }
            showTranscription()
        }
        // Done on a soft keyboard, Enter on a hardware one.
        address.setOnEditorActionListener { _, action, event ->
            val entered = action == EditorInfo.IME_ACTION_DONE ||
                (event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN)
            if (entered) saveAddress()
            entered || event?.keyCode == KeyEvent.KEYCODE_ENTER
        }
        address.setText(Settings.address(this).orEmpty())

        // Folding or unfolding the phone makes the screen again with a saved state, and recents can start it again
        // with the intent it first had: neither is the user opening it.
        val fromHistory = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (savedInstanceState == null && !fromHistory) opened(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        opened(intent)
    }

    /** The user opened the app. Only the side button, by the assist action, starts or stops a recording. */
    private fun opened(intent: Intent) {
        if (intent.action == Intent.ACTION_ASSIST) toggle()
    }

    private fun toggle() {
        main.removeCallbacks(leave)
        when {
            Recording.state is Recording.State.Transcribing -> return
            Recording.active -> RecordingService.stop(this)
            checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED ->
                RecordingService.start(this)
            else -> askForMicrophone()
        }
    }

    /** The system shows its question only on an unlocked phone. */
    private fun askForMicrophone() {
        val ask = { requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO, Manifest.permission.POST_NOTIFICATIONS), 0) }
        if (!locked()) return ask()
        getSystemService(KeyguardManager::class.java).requestDismissKeyguard(
            this,
            object : KeyguardManager.KeyguardDismissCallback() {
                override fun onDismissSucceeded() = ask()
            },
        )
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<String>, grantResults: IntArray) {
        val microphone = permissions.indexOf(Manifest.permission.RECORD_AUDIO)
        if (microphone >= 0 && grantResults.getOrNull(microphone) == PackageManager.PERMISSION_GRANTED) {
            RecordingService.start(this)
        }
        show()
    }

    override fun onStart() {
        super.onStart()
        Recording.listen(render)
        Uploads.schedule(this)
        show()
    }

    override fun onStop() {
        Recording.unlisten(render)
        main.removeCallbacks(leave)
        timer.stop()
        super.onStop()
    }

    private fun show() {
        val state = Recording.state
        val allowed = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        val active = state is Recording.State.Active
        val transcribing = state is Recording.State.Transcribing

        reactor.state = when {
            active -> ReactorView.State.Listening
            transcribing -> ReactorView.State.Thinking
            !allowed || state is Recording.State.Failed -> ReactorView.State.Offline
            else -> ReactorView.State.Standby
        }
        status.setTextColor(Hud.color(this, if (reactor.state == ReactorView.State.Offline) R.attr.hudDanger else R.attr.hudCaption))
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
            active -> getString(R.string.recording_hint)
            transcribing -> getString(R.string.transcribing_hint)
            !allowed -> getString(R.string.needs_microphone_hint)
            state is Recording.State.Saved -> getString(R.string.saved_hint)
            state is Recording.State.Failed -> ""
            else -> getString(R.string.idle_hint)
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
        // A recording goes on with the screen off, but while the screen shows it, it stays on.
        if (active) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }

        val queue = voiceNoteQueue()
        val count = queue.waiting().size
        waiting.text =
            if (count == 0) getString(R.string.waiting_none) else resources.getQuantityString(R.plurals.waiting, count, count)
        // Amber, dashed: a capture the backend has not taken yet, as in the web client.
        if (count == 0) {
            waiting.background = null
            waiting.setTextColor(Hud.color(this, R.attr.hudMuted))
        } else {
            Hud.pendingChip(waiting)
            waiting.setTextColor(Hud.color(this, R.attr.hudPending))
        }
        val isUnlocked = !locked()
        notice.text = when {
            Settings.address(this) != null -> ""
            isUnlocked -> getString(R.string.address_missing_unlocked)
            else -> getString(R.string.address_missing)
        }
        notice.visibility = if (notice.text.isEmpty()) View.GONE else View.VISIBLE
        unlocked.visibility = if (isUnlocked) View.VISIBLE else View.GONE
        val refusedNotes = queue.refused().size
        refused.visibility = if (refusedNotes > 0) View.VISIBLE else View.GONE
        refusedCount.text = resources.getQuantityString(R.plurals.refused, refusedNotes, refusedNotes)
        val setAside = queue.untranscribed().size
        untranscribed.visibility = if (setAside > 0) View.VISIBLE else View.GONE
        untranscribedCount.text = resources.getQuantityString(R.plurals.untranscribed, setAside, setAside)

        // From the lock screen the user pressed, spoke and pressed: the phone goes back to sleep on its own.
        main.removeCallbacks(leave)
        if (state is Recording.State.Saved || state is Recording.State.Discarded) main.postDelayed(leave, 2_500)
    }

    /** One row per theme, the chosen one marked. Choosing makes the screen again in that theme. */
    private fun showThemes() {
        val rows = findViewById<LinearLayout>(R.id.themes)
        val chosen = Settings.theme(this)
        for (theme in HudTheme.entries) {
            option(rows, theme.label, theme == chosen, Hud.swatch(this, getColor(theme.swatch))) {
                if (theme == Settings.theme(this)) return@option
                Settings.setTheme(this, theme)
                // Made again with a saved state, so this starts and stops nothing; a recording goes on in its service.
                recreate()
            }
        }
    }

    /** Where a voice note becomes text, and on the phone in which language, with the state of its speech pack. */
    private fun showTranscription() {
        val where = Settings.transcription(this)
        val language = Settings.language(this)
        val rows = findViewById<LinearLayout>(R.id.transcriptions)
        rows.removeAllViews()
        for ((choice, label) in listOf(
            Transcription.LAPTOP to R.string.transcription_laptop,
            Transcription.PHONE to R.string.transcription_phone,
        )) {
            option(rows, label, choice == where) {
                Settings.setTranscription(this, choice)
                // Audio that waits is now transcribed, or sent, the new way.
                Uploads.schedule(this)
                showTranscription()
            }
        }
        findViewById<View>(R.id.on_phone).visibility = if (where == Transcription.PHONE) View.VISIBLE else View.GONE
        if (where != Transcription.PHONE) return
        val languages = findViewById<LinearLayout>(R.id.languages)
        languages.removeAllViews()
        for (choice in SpeechLanguage.entries) {
            option(languages, choice.label, choice == language) {
                Settings.setLanguage(this, choice)
                showTranscription()
            }
        }
        val status = findViewById<TextView>(R.id.pack_status)
        val download = findViewById<Button>(R.id.download_pack)
        status.setText(R.string.pack_checking)
        status.setTextColor(Hud.color(this, R.attr.hudMuted))
        download.visibility = View.GONE
        SpeechPacks.check(this, language) { pack ->
            if (isDestroyed || Settings.language(this) != language) return@check
            status.setText(
                when (pack) {
                    SpeechPack.INSTALLED -> R.string.pack_installed
                    SpeechPack.DOWNLOADING -> R.string.pack_downloading
                    SpeechPack.AVAILABLE -> R.string.pack_available
                    SpeechPack.UNSUPPORTED -> R.string.pack_unsupported
                    SpeechPack.NO_RECOGNISER -> R.string.pack_no_recogniser
                },
            )
            val ready = pack == SpeechPack.INSTALLED
            status.setTextColor(
                Hud.color(this, when {
                    ready -> R.attr.hudMuted
                    pack == SpeechPack.AVAILABLE || pack == SpeechPack.DOWNLOADING -> R.attr.hudPending
                    else -> R.attr.hudDanger
                }),
            )
            download.isEnabled = true
            download.visibility = if (pack == SpeechPack.AVAILABLE) View.VISIBLE else View.GONE
        }
    }

    /** `.hud-option`: a row of a choice, the chosen one marked. */
    private fun option(rows: LinearLayout, label: Int, chosen: Boolean, swatch: Drawable? = null, choose: () -> Unit) {
        val row = Button(ContextThemeWrapper(this, R.style.Hud_Option), null, 0, R.style.Hud_Option)
        row.setText(label)
        row.isSelected = chosen
        row.setTextColor(Hud.color(this, if (chosen) R.attr.hudAccentStrong else R.attr.hudMuted))
        row.setCompoundDrawablesRelativeWithIntrinsicBounds(swatch, null, null, null)
        Hud.button(row, Hud.Button.Quiet)
        row.setOnClickListener { choose() }
        rows.addView(row, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
    }

    private fun saveAddress() {
        val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        val normalised = Uploader.normalise(address.text.toString(), allowHttp = debuggable)
        if (normalised == null) {
            address.error = getString(R.string.address_invalid)
            return
        }
        Settings.setAddress(this, normalised)
        address.setText(normalised)
        address.clearFocus()
        Uploads.schedule(this)
        show()
    }

    private fun locked(): Boolean = getSystemService(KeyguardManager::class.java).isKeyguardLocked
}
