package community.flock.personalassistant

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.ContextThemeWrapper
import android.view.KeyEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.JavascriptInterface
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.EditText
import android.widget.TextView
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher

/**
 * The one screen of the app (ADR 0044), with two views: Assistant, the web client of the assistant from its address,
 * and Voice notes, the recorder (ADR 0034). The client's Sessions panel opens Voice notes and starts a voice note, next
 * to New session; Voice notes goes back with its Assistant button or the back gesture. The assist action, the side
 * button's press and hold, opens Voice notes and starts a recording, and the next one stops it.
 *
 * Over the lock screen only the recorder shows, without the way back to the client: the screen may show over the lock screen only once
 * the assist action asked for it, and stops as soon as the phone is unlocked or the voice note is saved. The client
 * and everything it holds need an unlocked phone.
 *
 * The client reaches the app through `window.PersonalAssistantAndroid` (Bridge): it records a voice note, switches to
 * Voice notes, and reads and changes this phone's settings, which its Settings page shows under This phone.
 */
class MainActivity : Activity() {
    enum class Tab { ASSISTANT, VOICE_NOTES }

    private val main = Handler(Looper.getMainLooper())
    private val render: () -> Unit = {
        show()
        notifyClient()
    }

    private lateinit var root: View
    private lateinit var web: WebView
    private lateinit var connect: View
    private lateinit var connectTitle: TextView
    private lateinit var connectBody: TextView
    private lateinit var address: EditText
    private lateinit var toAssistant: Button
    private lateinit var voice: VoiceNotesPanel

    private var tab = Tab.ASSISTANT

    /** The theme this screen was made in. The client can choose another; Voice notes then takes it. */
    private lateinit var made: HudTheme


    /** The assist action showed this screen over the lock screen. */
    private var overLock = false

    /** The client's voice note button started the recording: once it is saved, the client shows again. */
    private var fromClient = false

    /** The address the client was loaded from; a new one loads it again. */
    private var loaded: String? = null
    private var failed = false

    /** The address moved to another origin: once its page loaded, back no longer reaches the old one. */
    private var clearHistory = false

    /** WebView reported a failed load of the page; whether the client failed is known once the page finished. */
    private var mainFrameError = false

    /** The speech pack of the chosen language, once checked; the client's This phone section shows it. */
    private var pack: SpeechPack? = null

    /** The window shows the assistant's origin. Set on the main thread, read by the bridge on the WebView's thread. */
    @Volatile
    private var clientShown = false

    private val leave = Runnable {
        if (Recording.active) return@Runnable
        if (fromClient) {
            fromClient = false
            select(Tab.ASSISTANT)
        } else if (overLock && locked()) {
            // From the lock screen the user pressed, spoke and pressed: the lock screen comes back on its own.
            stopShowingOverLock()
        }
    }

    private val back = OnBackInvokedCallback { goBack() }
    private var backRegistered = false

    /** The phone was unlocked while this screen showed over the lock screen: the bar and the client come back. */
    private val unlocked = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = show()
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        made = Settings.theme(this)
        setTheme(made.style)
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        root = findViewById(R.id.root)
        web = findViewById(R.id.web)
        connect = findViewById(R.id.connect)
        connectTitle = findViewById(R.id.connect_title)
        connectBody = findViewById(R.id.connect_body)
        address = findViewById(R.id.address)
        toAssistant = findViewById(R.id.to_assistant)
        voice = VoiceNotesPanel(this, onRecord = {
            // A stop keeps fromClient: a voice note the client started still brings the client back once saved.
            if (!Recording.active) fromClient = false
            toggle()
        }, changed = render)

        root.setOnApplyWindowInsetsListener { view, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.ime())
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }

        Hud.frame(findViewById(R.id.connect_frame))
        Hud.input(address)
        Hud.button(findViewById(R.id.connect_button), Hud.Button.Plain)
        findViewById<Button>(R.id.connect_button).setOnClickListener { connectTo(address.text.toString()) }
        // Go on a soft keyboard, Enter on a hardware one.
        address.setOnEditorActionListener { _, action, event ->
            val entered = action == EditorInfo.IME_ACTION_GO ||
                (event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN)
            if (entered) connectTo(address.text.toString())
            entered || event?.keyCode == KeyEvent.KEYCODE_ENTER
        }
        address.setText(Settings.address(this).orEmpty())
        Hud.button(toAssistant, Hud.Button.Quiet)
        Hud.button(findViewById(R.id.connect_voice_notes), Hud.Button.Plain)
        toAssistant.setOnClickListener { select(Tab.ASSISTANT) }
        findViewById<Button>(R.id.connect_voice_notes).setOnClickListener { select(Tab.VOICE_NOTES) }
        paint(made)

        web.settings.apply {
            javaScriptEnabled = true
            // localStorage holds the theme and the assistant's name; IndexedDB holds the Capture Buffer (ADR 0010).
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
        }
        web.addJavascriptInterface(Bridge(), BRIDGE)
        web.webViewClient = Client()

        if (savedInstanceState != null) {
            tab = savedInstanceState.getString(TAB)?.let { runCatching { Tab.valueOf(it) }.getOrNull() } ?: Tab.ASSISTANT
            overLock = savedInstanceState.getBoolean(OVER_LOCK)
            fromClient = savedInstanceState.getBoolean(FROM_CLIENT)
            if (overLock) showOverLock()
            if (Settings.address(this) != null && web.restoreState(savedInstanceState) != null) loaded = Settings.address(this)
        }
        // Folding or unfolding the phone makes the screen again with a saved state, and recents can start it again
        // with the intent it first had: neither is the user opening it.
        val fromHistory = intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
        if (savedInstanceState == null && !fromHistory) opened(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        opened(intent)
    }

    /** The user opened the app. The assist action records; the recording's notification shows the recorder. */
    private fun opened(intent: Intent) {
        when {
            intent.action == Intent.ACTION_ASSIST -> {
                fromClient = false
                if (locked()) showOverLock()
                select(Tab.VOICE_NOTES)
                toggle()
            }
            intent.getStringExtra(EXTRA_TAB) == Tab.VOICE_NOTES.name -> select(Tab.VOICE_NOTES)
            intent.action == Intent.ACTION_MAIN && intent.hasCategory(Intent.CATEGORY_LAUNCHER) -> select(Tab.ASSISTANT)
        }
    }

    override fun onStart() {
        super.onStart()
        Recording.listen(render)
        // A protected broadcast that only the system sends, so the receiver needs no export.
        registerReceiver(unlocked, IntentFilter(Intent.ACTION_USER_PRESENT), RECEIVER_NOT_EXPORTED)
        Uploads.schedule(this)
        // The laptop may be back: the client is tried again each time the app comes to the front.
        if (failed) Settings.address(this)?.let { load(it, force = true) }
        show()
    }

    override fun onResume() {
        super.onResume()
        web.onResume()
        show()
    }

    override fun onPause() {
        web.onPause()
        super.onPause()
    }

    override fun onStop() {
        Recording.unlisten(render)
        unregisterReceiver(unlocked)
        main.removeCallbacks(leave)
        voice.stopTimer()
        super.onStop()
    }

    /** The window also gains focus when the keyguard goes away. */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) show()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        outState.putString(TAB, tab.name)
        outState.putBoolean(OVER_LOCK, overLock)
        outState.putBoolean(FROM_CLIENT, fromClient)
        web.saveState(outState)
    }

    override fun onDestroy() {
        web.destroy()
        super.onDestroy()
    }

    private fun select(next: Tab) {
        tab = next
        // Made again in the client's theme, with a saved state: the recording goes on in its service, and the client
        // comes back from the WebView's saved history.
        if (next == Tab.VOICE_NOTES && Settings.theme(this) != made) return recreate()
        show()
    }

    private fun show() {
        val locked = locked()
        // Unlocked: the screen no longer shows over the lock screen, so locking the phone hides the client again.
        if (!locked && overLock) stopShowingOverLock()
        val shown = if (locked) Tab.VOICE_NOTES else tab
        val address = Settings.address(this)
        if (!locked && address != null) load(address, force = false)

        toAssistant.visibility = if (locked) View.GONE else View.VISIBLE
        voice.view.visibility = if (shown == Tab.VOICE_NOTES) View.VISIBLE else View.GONE
        val assistant = shown == Tab.ASSISTANT
        val connecting = address == null || failed
        web.visibility = if (assistant && !connecting) View.VISIBLE else View.GONE
        connect.visibility = if (assistant && connecting) View.VISIBLE else View.GONE
        if (connecting) {
            connectTitle.setText(if (address == null) R.string.connect_first else R.string.connect_unreachable)
            connectBody.setText(if (address == null) R.string.connect_first_body else R.string.connect_unreachable_body)
        }

        voice.show(locked)
        // A recording goes on with the screen off, but while the screen shows it, it stays on.
        if (Recording.active && shown == Tab.VOICE_NOTES) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }

        main.removeCallbacks(leave)
        val done = Recording.state is Recording.State.Saved || Recording.state is Recording.State.Discarded
        if (done && (fromClient || (overLock && locked))) main.postDelayed(leave, 2_500)
        updateBack(locked)
    }

    private fun showOverLock() {
        overLock = true
        setShowWhenLocked(true)
        setTurnScreenOn(true)
    }

    private fun stopShowingOverLock() {
        overLock = false
        setShowWhenLocked(false)
        setTurnScreenOn(false)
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

    /** Back goes back in the client's history, and from Voice notes to the client, before it leaves the app. */
    private fun canGoBack(locked: Boolean): Boolean =
        !locked && (tab == Tab.VOICE_NOTES || (web.visibility == View.VISIBLE && web.canGoBack()))

    private fun goBack() {
        if (tab == Tab.VOICE_NOTES) select(Tab.ASSISTANT) else web.goBack()
    }

    @Deprecated("Android 13 and later go through the OnBackInvokedCallback")
    override fun onBackPressed() {
        if (canGoBack(locked())) goBack() else @Suppress("DEPRECATION") super.onBackPressed()
    }

    /** Android 13 and later: the callback is registered only while back stays in the app, so the system's back leaves. */
    private fun updateBack(locked: Boolean) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val wanted = canGoBack(locked)
        if (wanted == backRegistered) return
        if (wanted) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, back)
        } else {
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(back)
        }
        backRegistered = wanted
    }

    private fun load(address: String, force: Boolean) {
        if (!force && address == loaded) return
        loaded = address
        // Failed stays until the client loads (Client.onPageFinished): a try again shows Unreachable until then.
        val current = web.url
        if (force && current != null && ClientOrigin.matches(address, current)) web.reload() else web.loadUrl(address)
    }

    /** Null when the address was taken; otherwise why not. */
    private fun setAddress(entered: String): String? {
        val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        val normalised = Uploader.normalise(entered, allowHttp = debuggable) ?: return getString(R.string.address_invalid)
        if (Settings.address(this)?.let { ClientOrigin.matches(it, normalised) } != true) clearHistory = true
        Settings.setAddress(this, normalised)
        address.setText(normalised)
        load(normalised, force = true)
        Uploads.schedule(this)
        render()
        return null
    }

    private fun connectTo(entered: String) {
        val problem = setAddress(entered)
        if (problem != null) {
            address.error = problem
            return
        }
        address.clearFocus()
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(address.windowToken, 0)
    }

    /**
     * Paints what shows around the client in [theme] at once: the backdrop behind the system bars and the web view's
     * own background. The Voice notes view takes the theme when it is opened (select).
     */
    private fun paint(theme: HudTheme) {
        val c = ContextThemeWrapper(this, theme.style)
        root.background = Hud.Backdrop(c)
        web.setBackgroundColor(Hud.color(c, R.attr.hudPage))
        window.decorView.setBackgroundColor(Hud.color(c, R.attr.hudPage))
        val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (theme == HudTheme.Gilded) light else 0, light)
    }

    /** Tells the client that the phone's settings or voice notes changed; its This phone section reads them again. */
    private fun notifyClient() {
        if (clientShown) web.evaluateJavascript("window.dispatchEvent(new Event('$CHANGED_EVENT'))", null)
    }

    private fun checkPack() {
        if (Settings.transcription(this) != Transcription.PHONE) return
        val language = Settings.language(this)
        SpeechPacks.check(this, language) { result ->
            if (isDestroyed || Settings.language(this) != language) return@check
            pack = result
            notifyClient()
        }
    }

    private fun phoneSettings(): PhoneSettings {
        val queue = voiceNoteQueue()
        return PhoneSettings(
            address = Settings.address(this),
            transcription = Settings.transcription(this),
            language = Settings.language(this),
            languages = SpeechLanguage.entries.map { it to getString(it.label) },
            speechPack = pack,
            waiting = queue.waiting().size,
            refused = queue.refused().size,
            untranscribed = queue.untranscribed().size,
            recording = Recording.active,
        )
    }

    /** A link off the assistant's origin opens in the browser, so this window stays on the client. */
    private fun openOutside(uri: Uri) {
        try {
            startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
        } catch (_: ActivityNotFoundException) {
            // Nothing on the phone opens it: the link does nothing, as a dead link would.
        }
    }

    private fun onClient(url: String?): Boolean {
        val address = Settings.address(this) ?: return false
        return url != null && ClientOrigin.matches(address, url)
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (onClient(request.url.toString())) return false
            // Only a tap opens the browser: a redirect or a frame of the page goes nowhere.
            if (request.hasGesture()) openOutside(request.url)
            return true
        }

        override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
            clientShown = onClient(url)
            mainFrameError = false
        }

        /**
         * Not proof the client failed: WebView reports the network's failure to fetch the page even when the service
         * worker answered it with the cached shell (ADR 0010). Whether the shell is there is checked once it finished.
         */
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (request.isForMainFrame) mainFrameError = true
        }

        /** `tailscale serve` answers 502 while the client's server is down: as out of reach as a failed fetch. */
        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
            if (request.isForMainFrame && response.statusCode >= 500) mainFrameError = true
        }

        override fun onPageFinished(view: WebView, url: String) {
            // clearHistory takes effect only once the new page is in the history.
            if (clearHistory && onClient(url)) {
                clearHistory = false
                view.clearHistory()
            }
            if (!mainFrameError) return loaded(url)
            mainFrameError = false
            // The client's shell has #root; WebView's error page has not. No shell: a first load, or one after the
            // cache was cleared, with the laptop out of reach.
            view.evaluateJavascript("document.getElementById('root') !== null") { shell ->
                if (isDestroyed) return@evaluateJavascript
                if (shell == "true") return@evaluateJavascript loaded(url)
                failed = true
                clientShown = false
                show()
            }
        }

        /** The client is there: from the laptop, or the cached shell while the laptop is out of reach. */
        private fun loaded(url: String) {
            if (!failed) return
            failed = false
            clientShown = onClient(url)
            show()
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            // WebView's error page runs none of the client's code, so it never calls the bridge.
            clientShown = onClient(url)
            updateBack(locked())
        }
    }

    /**
     * What the client may ask of the app. A call comes on a thread of the WebView, and does nothing unless the window
     * shows the assistant's origin. A change goes to the main thread.
     */
    private inner class Bridge {
        /** Starts a voice note on the Voice notes tab, as the side button does; the Assistant tab comes back after. */
        @JavascriptInterface
        fun recordVoiceNote() = onMain {
            alignReactor {
                fromClient = true
                select(Tab.VOICE_NOTES)
                toggle()
            }
        }

        @JavascriptInterface
        fun openVoiceNotes() = onMain { alignReactor { select(Tab.VOICE_NOTES) } }

        /** The client's theme: the Voice notes tab and the system bars wear the same one. */
        @JavascriptInterface
        fun setTheme(key: String) = onMain {
            val theme = HudTheme.resolve(key)
            if (theme == Settings.theme(this@MainActivity)) return@onMain
            Settings.setTheme(this@MainActivity, theme)
            paint(theme)
            show()
        }

        /** The assistant's name, for the header of the Voice notes tab. */
        @JavascriptInterface
        fun setAssistantName(name: String) = onMain {
            // The backend allows 1 to 40 characters on one line; anything else is not a name.
            val trimmed = name.trim()
            if (trimmed.isEmpty() || trimmed.codePointCount(0, trimmed.length) > 40 || trimmed.any { it.isISOControl() }) return@onMain
            if (trimmed == Settings.assistantName(this@MainActivity)) return@onMain
            Settings.setAssistantName(this@MainActivity, trimmed)
            voice.showName()
        }

        /** This phone's settings, as JSON (PhoneSettings). */
        @JavascriptInterface
        fun phoneSettings(): String = if (clientShown) this@MainActivity.phoneSettings().json() else "null"

        /** Takes the address and loads the client from it; returns why not, or an empty string. */
        @JavascriptInterface
        fun setAddress(entered: String): String {
            if (!clientShown) return ""
            val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
            if (Uploader.normalise(entered, allowHttp = debuggable) == null) return getString(R.string.address_invalid)
            onMain { this@MainActivity.setAddress(entered) }
            return ""
        }

        @JavascriptInterface
        fun setTranscription(key: String) = onMain {
            Settings.setTranscription(this@MainActivity, Transcription.resolve(key))
            // Audio that waits is now transcribed, or sent, the new way.
            Uploads.schedule(this@MainActivity)
            pack = null
            notifyClient()
            checkPack()
        }

        @JavascriptInterface
        fun setLanguage(tag: String) = onMain {
            Settings.setLanguage(this@MainActivity, SpeechLanguage.resolve(tag))
            pack = null
            notifyClient()
            checkPack()
        }

        @JavascriptInterface
        fun checkSpeechPack() = onMain { checkPack() }

        @JavascriptInterface
        fun downloadSpeechPack() = onMain {
            pack = SpeechPack.DOWNLOADING
            notifyClient()
            SpeechPacks.download(this@MainActivity, Settings.language(this@MainActivity)) { checkPack() }
        }

        /**
         * Asks the client where its cold open draws the reactor, so Voice notes draws its own in the same place, and
         * then goes on. Without a cold open on screen the reactor stays where the client last drew it.
         */
        private fun alignReactor(then: () -> Unit) {
            web.evaluateJavascript(REACTOR_TOP) { top ->
                if (isDestroyed) return@evaluateJavascript
                top.toFloatOrNull()?.let { voice.alignTo(it) }
                then()
            }
        }

        private fun onMain(action: () -> Unit) {
            if (!clientShown) return
            main.post { if (clientShown && !locked()) action() }
        }
    }

    private fun locked(): Boolean = getSystemService(KeyguardManager::class.java).isKeyguardLocked

    companion object {
        /** The tab to show, from the recording's notification. */
        const val EXTRA_TAB = "tab"
        /** The bridge's name on window, and the event it fires: client/src/ui/android-bridge/contract.json. */
        const val BRIDGE = "PersonalAssistantAndroid"
        const val CHANGED_EVENT = "personal-assistant-android"
        private const val TAB = "tab"
        private const val OVER_LOCK = "over-lock"
        private const val FROM_CLIENT = "from-client"

        /** The top of the cold open's reactor in the client's viewport (Transcript.tsx, `.cold-reactor`), or null. */
        private const val REACTOR_TOP = "document.querySelector('.cold-reactor')?.getBoundingClientRect().top ?? null"
    }
}
