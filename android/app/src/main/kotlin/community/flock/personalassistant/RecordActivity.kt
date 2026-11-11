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
        address = findViewById(R.id.address)

        Hud.button(primary, Hud.Button.Primary)
        Hud.button(discard, Hud.Button.Danger)
        Hud.button(findViewById(R.id.retry_refused), Hud.Button.Plain)
        Hud.button(findViewById(R.id.delete_refused), Hud.Button.Danger)
        Hud.button(findViewById(R.id.save_address), Hud.Button.Plain)
        Hud.input(address)
        Hud.frame(unlocked)
        showThemes()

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

        reactor.state = when {
            active -> ReactorView.State.Listening
            !allowed || state is Recording.State.Failed -> ReactorView.State.Offline
            else -> ReactorView.State.Standby
        }
        status.setTextColor(Hud.color(this, if (reactor.state == ReactorView.State.Offline) R.attr.hudDanger else R.attr.hudCaption))
        status.setText(
            when {
                active -> R.string.recording
                !allowed -> R.string.needs_microphone
                state is Recording.State.Saved -> R.string.saved
                state is Recording.State.Discarded -> R.string.discarded
                state is Recording.State.Failed -> R.string.could_not_record
                else -> R.string.idle
            },
        )
        hint.text = when {
            active -> getString(R.string.recording_hint)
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

        // From the lock screen the user pressed, spoke and pressed: the phone goes back to sleep on its own.
        main.removeCallbacks(leave)
        if (state is Recording.State.Saved || state is Recording.State.Discarded) main.postDelayed(leave, 2_500)
    }

    /** One row per theme, the chosen one marked. Choosing makes the screen again in that theme. */
    private fun showThemes() {
        val rows = findViewById<LinearLayout>(R.id.themes)
        val chosen = Settings.theme(this)
        for (theme in HudTheme.entries) {
            val row = Button(ContextThemeWrapper(this, R.style.Hud_Option), null, 0, R.style.Hud_Option)
            row.setText(theme.label)
            row.isSelected = theme == chosen
            row.setTextColor(Hud.color(this, if (row.isSelected) R.attr.hudAccentStrong else R.attr.hudMuted))
            row.setCompoundDrawablesRelativeWithIntrinsicBounds(Hud.swatch(this, getColor(theme.swatch)), null, null, null)
            Hud.button(row, Hud.Button.Quiet)
            row.setOnClickListener {
                if (theme == Settings.theme(this)) return@setOnClickListener
                Settings.setTheme(this, theme)
                // Made again with a saved state, so this starts and stops nothing; a recording goes on in its service.
                recreate()
            }
            rows.addView(row, LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT))
        }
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
