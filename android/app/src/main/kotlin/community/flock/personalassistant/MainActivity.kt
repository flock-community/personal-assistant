package community.flock.personalassistant

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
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
import android.util.Log
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.RenderProcessGoneDetail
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
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

/**
 * The one screen of the app (ADR 0044), with two views: Assistant, the web client of the assistant from its address,
 * and Voice notes, the recorder (ADR 0056). The client's Sessions panel opens Voice notes and starts a voice note, next
 * to New session; Voice notes goes back with its Assistant button or the back gesture. The assist action, the side
 * button's press and hold, opens Voice notes and starts a recording, and the next one stops it.
 *
 * Over the lock screen only the recorder shows, without the way back to the client: the screen may show over the lock screen only once
 * the assist action asked for it, and stops as soon as the phone is unlocked or the voice note is saved. The client
 * and everything it holds need an unlocked phone.
 *
 * The client reaches the app through `window.PersonalAssistantAndroid` ([Bridge]), which the WebView offers to pages of
 * the assistant's origin only: it records a voice note, switches to Voice notes, sends its look, and reads and changes
 * this phone's settings, which its Settings page shows under This phone.
 */
class MainActivity : Activity(), BridgeHost {
    enum class Tab { ASSISTANT, VOICE_NOTES }

    private val main = Handler(Looper.getMainLooper())
    private val render: () -> Unit = {
        show()
        notifyClient()
    }

    private lateinit var root: View
    private lateinit var web: WebView
    private val page = ClientPage()
    private lateinit var connect: View
    private lateinit var connectTitle: TextView
    private lateinit var connectBody: TextView
    private lateinit var connectReactor: ReactorView
    private lateinit var addressLabel: View
    private lateinit var addressRow: View
    private lateinit var address: EditText
    private lateinit var toAssistant: Button
    private lateinit var voice: VoiceNotesPanel

    private var tab = Tab.ASSISTANT

    /** The client's look, as it last sent it: the Voice notes view and the system bars wear it. */
    private var palette = Palette.Default

    private val bridge = Bridge(this)

    /** The origin the WebView offers the bridge to; a new address moves it. */
    private var bridged: String? = null

    /** The client's page, once it has posted to the bridge: where the app posts what changed on the phone. */
    private var client: JavaScriptReplyProxy? = null

    /** Text another app shared to this one, until the client took it into its composer. */
    private var shared: String? = null

    /** The question whether the app moves to another address, while it shows. */
    private var asking: AlertDialog? = null

    /** The assist action showed this screen over the lock screen. */
    private var overLock = false

    /** The client's voice note button started the recording: once it is saved, the client shows again. */
    private var fromClient = false

    /** The address the client was loaded from; a new one loads it again. */
    private var loaded: String? = null

    /** The address moved to another origin: once its page loaded, back no longer reaches the old one. */
    private var clearHistory = false

    /** The speech pack of the chosen language, once checked; the client's This phone section shows it. */
    private var pack: SpeechPack? = null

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

    /** No hello came in time: Unreachable shows, and the load goes on, so a late client still takes over. */
    private val connectTimeout = Runnable {
        page.timedOut()
        show()
    }

    private val back = OnBackInvokedCallback { goBack() }
    private var backRegistered = false

    /** The phone was unlocked while this screen showed over the lock screen: the bar and the client come back. */
    private val unlocked = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = show()
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        palette = Settings.palette(this)
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        root = findViewById(R.id.root)
        web = findViewById(R.id.web)
        connect = findViewById(R.id.connect)
        connectTitle = findViewById(R.id.connect_title)
        connectBody = findViewById(R.id.connect_body)
        connectReactor = findViewById(R.id.connect_reactor)
        addressLabel = findViewById(R.id.address_label)
        addressRow = findViewById(R.id.address_row)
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

        findViewById<Button>(R.id.connect_button).setOnClickListener { connectTo(address.text.toString()) }
        // Go on a soft keyboard, Enter on a hardware one.
        address.setOnEditorActionListener { _, action, event ->
            val entered = action == EditorInfo.IME_ACTION_GO ||
                (event?.keyCode == KeyEvent.KEYCODE_ENTER && event.action == KeyEvent.ACTION_DOWN)
            if (entered) connectTo(address.text.toString())
            entered || event?.keyCode == KeyEvent.KEYCODE_ENTER
        }
        address.setText(Settings.address(this).orEmpty())
        toAssistant.setOnClickListener { select(Tab.ASSISTANT) }
        findViewById<Button>(R.id.connect_voice_notes).setOnClickListener { select(Tab.VOICE_NOTES) }
        paint()

        prepare(web)

        if (savedInstanceState != null) {
            tab = savedInstanceState.getString(TAB)?.let { runCatching { Tab.valueOf(it) }.getOrNull() } ?: Tab.ASSISTANT
            overLock = savedInstanceState.getBoolean(OVER_LOCK)
            fromClient = savedInstanceState.getBoolean(FROM_CLIENT)
            if (overLock) showOverLock()
            // The restored page loads now: the bridge must be offered first, or it has none (offerBridge).
            Settings.address(this)?.let { saved ->
                offerBridge(saved)
                if (web.restoreState(savedInstanceState) != null) loaded = saved
            }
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
            intent.action == Intent.ACTION_SEND -> {
                // Another app shared text or a link: the client puts it in its composer, and the user sends it.
                // A CharSequence: some apps share styled text, which getStringExtra reads as none.
                val text = listOfNotNull(
                    intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)?.toString(),
                    intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString(),
                ).map { it.trim() }.filter { it.isNotEmpty() }.distinct().joinToString("\n")
                if (text.isNotEmpty()) shared = text.take(SHARED_CHARS)
                select(Tab.ASSISTANT)
                notifyClient()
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
        if (page.failed) Settings.address(this)?.let { load(it, force = true) }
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
        asking?.dismiss()
        web.destroy()
        super.onDestroy()
    }

    private fun select(next: Tab) {
        tab = next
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
        // Until the client said hello, a page is no proof of it: a wrong address can answer with another site.
        val waiting = address != null && page.connecting
        val instead = address == null || page.failed || waiting
        // Invisible, not gone, while the app waits: the client lays itself out at the size it will show at.
        web.visibility = when {
            assistant && !instead -> View.VISIBLE
            address != null -> View.INVISIBLE
            else -> View.GONE
        }
        connect.visibility = if (assistant && instead) View.VISIBLE else View.GONE
        connectReactor.visibility = if (waiting) View.VISIBLE else View.GONE
        addressLabel.visibility = if (waiting) View.GONE else View.VISIBLE
        addressRow.visibility = if (waiting) View.GONE else View.VISIBLE
        when {
            address == null -> {
                connectTitle.setText(R.string.connect_first)
                connectBody.setText(R.string.connect_first_body)
            }
            waiting -> {
                connectTitle.setText(R.string.connect_connecting)
                connectBody.text = runCatching { java.net.URI(address).host }.getOrNull() ?: address
            }
            page.failed -> {
                connectTitle.setText(R.string.connect_unreachable)
                connectBody.setText(R.string.connect_unreachable_body)
            }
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

    // Android 12 still calls this one; lint only knows that Android 13 and later do not.
    @SuppressLint("GestureBackNavigation")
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

    @SuppressLint("SetJavaScriptEnabled")
    private fun prepare(web: WebView) {
        web.settings.apply {
            javaScriptEnabled = true
            // localStorage holds the theme and the assistant's name; IndexedDB holds the Capture Buffer (ADR 0010).
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
        }
        web.webViewClient = Client()
        web.setBackgroundColor(palette[Role.Page])
    }

    /**
     * The WebView's renderer is gone: the system killed it for memory, or it crashed. This WebView shows nothing any
     * more and cannot be used again, so a new one takes its place and loads the client. The client's storage is the
     * app's, so the Capture Buffer is still there (ADR 0010); the recorder and its service are not touched.
     */
    private fun replaceWeb() {
        val gone = web
        val parent = gone.parent as ViewGroup
        val index = parent.indexOfChild(gone)
        val fresh = WebView(this).apply {
            id = R.id.web
            layoutParams = gone.layoutParams
            visibility = gone.visibility
        }
        parent.removeView(gone)
        gone.destroy()
        parent.addView(fresh, index)
        web = fresh
        prepare(fresh)
        bridged = null
        client = null
        loaded = null
        clearHistory = false
        page.started()
        show()
    }

    private fun load(address: String, force: Boolean) {
        if (!force && address == loaded) return
        loaded = address
        page.loading(address)
        main.removeCallbacks(connectTimeout)
        if (!page.arrived) main.postDelayed(connectTimeout, CONNECT_MILLIS)
        offerBridge(address)
        // Failed stays until the client loads (ClientPage): a try again shows Unreachable until then.
        val current = web.url
        if (force && current != null && ClientOrigin.matches(address, current)) web.reload() else web.loadUrl(address)
    }

    /** The client posted to the bridge: it is on screen, and Connecting or Unreachable gives way to it. */
    private fun arrived() {
        main.removeCallbacks(connectTimeout)
        if (page.arrived && !page.failed) return
        page.heard()
        show()
    }

    /**
     * Offers the bridge to pages of [address]'s origin, and to no other: the WebView puts it on no page of another
     * origin, in no frame (ADR 0044). It takes effect for the next page that loads.
     */
    private fun offerBridge(address: String) {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
        val origin = ClientOrigin.rule(address) ?: return
        if (origin == bridged) return
        if (bridged != null) WebViewCompat.removeWebMessageListener(web, Bridge.NAME)
        bridged = null
        try {
            WebViewCompat.addWebMessageListener(web, Bridge.NAME, setOf(origin)) { _, message, source, mainFrame, reply ->
                heard(message, source, mainFrame, reply)
            }
            bridged = origin
        } catch (e: IllegalArgumentException) {
            Log.w(TAG, "the bridge was not offered: ${e.javaClass.simpleName}")
        }
    }

    /**
     * A message of the client. The WebView already holds the bridge back from other origins; the app also takes none
     * from a frame inside the page, and on a locked phone only the hello, which changes nothing.
     */
    private fun heard(message: WebMessageCompat, source: Uri, mainFrame: Boolean, reply: JavaScriptReplyProxy) {
        if (!mainFrame || isDestroyed || !onClient(source.toString())) return
        val text = message.data ?: return
        client = reply
        arrived()
        bridge.receive(text, readOnly = locked())?.let(reply::postMessage)
    }

    /** Takes the address and loads the client from it. Null when the address was taken; otherwise why not. */
    private fun moveTo(entered: String): String? {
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
        val problem = moveTo(entered)
        if (problem != null) {
            address.error = problem
            return
        }
        address.clearFocus()
        getSystemService(InputMethodManager::class.java).hideSoftInputFromWindow(address.windowToken, 0)
    }

    /**
     * Paints the screen in the client's look, as it is: the backdrop behind the system bars, the web view's own
     * background, the connect screen and the Voice notes view. A new look needs no new screen.
     */
    private fun paint() {
        root.background = Hud.Backdrop(this, palette)
        web.setBackgroundColor(palette[Role.Page])
        window.decorView.setBackgroundColor(palette[Role.Page])
        val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        window.insetsController?.setSystemBarsAppearance(if (palette.light) light else 0, light)
        Hud.frame(findViewById(R.id.connect_frame), palette)
        connectReactor.palette = palette
        Hud.input(address, palette)
        Hud.button(findViewById(R.id.connect_button), Hud.Button.Plain, palette)
        Hud.button(findViewById(R.id.connect_voice_notes), Hud.Button.Plain, palette)
        Hud.button(toAssistant, Hud.Button.Quiet, palette)
        Hud.text(root, palette)
        voice.paint(palette)
    }

    /** Posts the phone's settings and voice notes to the client, after one changed; its This phone section shows them. */
    private fun notifyClient() {
        client?.postMessage(bridge.phone())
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

    override fun phoneSettings(): PhoneSettings {
        val counts = voiceNoteQueue().counts()
        return PhoneSettings(
            address = Settings.address(this),
            transcription = Settings.transcription(this),
            language = Settings.language(this),
            languages = SpeechLanguage.entries.map { it to getString(it.label) },
            speechPack = pack,
            waiting = counts.waiting,
            refused = counts.refused,
            untranscribed = counts.untranscribed,
            recording = Recording.active,
            storedIn = Settings.storedIn(this),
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
            // The page before this one is gone, and what the app posts to it with it.
            client = null
            page.started()
        }

        /** Not proof the client failed (ClientPage): whether the shell is there is checked once the page finished. */
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (request.isForMainFrame) page.fetchFailed()
        }

        /** `tailscale serve` answers 502 while the client's server is down: as out of reach as a failed fetch. */
        override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
            if (request.isForMainFrame && response.statusCode >= 500) page.fetchFailed()
        }

        override fun onPageFinished(view: WebView, url: String) {
            // clearHistory takes effect only once the new page is in the history.
            if (clearHistory && onClient(url)) {
                clearHistory = false
                view.clearHistory()
            }
            val was = page.failed
            if (!page.finished()) {
                // A page came. The client says hello as it starts: a page that does not soon is no client.
                if (!page.arrived) {
                    main.removeCallbacks(connectTimeout)
                    main.postDelayed(connectTimeout, HELLO_GRACE_MILLIS)
                }
                if (was) show()
                return
            }
            // The client's shell has #root; WebView's error page has not. No shell: a first load, or one after the
            // cache was cleared, with the laptop out of reach.
            view.evaluateJavascript("document.getElementById('root') !== null") { shell ->
                if (isDestroyed || view !== web) return@evaluateJavascript
                page.shell(present = shell == "true")
                // Without the bridge no hello can come: the shell is the proof there is.
                if (shell == "true" && bridged == null) arrived()
                if (page.failed) client = null
                if (page.failed != was) show()
            }
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            Log.w(TAG, "the client's renderer is gone${if (detail.didCrash()) ": it crashed" else ""}")
            // Not now: the WebView is still in the middle of telling.
            if (view === web) main.post { if (!isDestroyed && view === web) replaceWeb() }
            else view.destroy()
            return true
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
            updateBack(locked())
        }
    }

    // What the client asks over the bridge (BridgeHost). Each arrives on the main thread, from the assistant's origin,
    // on an unlocked phone (heard).

    override fun recordVoiceNote(reactor: ReactorPlace?) {
        voice.alignTo(reactor, web.width, web.height)
        fromClient = true
        select(Tab.VOICE_NOTES)
        toggle()
    }

    override fun openVoiceNotes(reactor: ReactorPlace?) {
        voice.alignTo(reactor, web.width, web.height)
        select(Tab.VOICE_NOTES)
    }

    override fun setLook(palette: Palette) {
        if (palette == this.palette) return
        this.palette = palette
        Settings.setPalette(this, palette)
        paint()
        show()
    }

    override fun setAssistantName(name: String) {
        if (name == Settings.assistantName(this)) return
        Settings.setAssistantName(this, name)
        voice.showName()
    }

    /**
     * The page asks the app to move to another address, where the client then loads from and every voice note goes.
     * The app asks the user first, in a dialog of its own that no page can answer: a page alone moves nothing.
     */
    override fun setAddress(address: String): String? {
        val debuggable = applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
        val normalised = Uploader.normalise(address, allowHttp = debuggable) ?: return getString(R.string.address_invalid)
        if (normalised == Settings.address(this)) return null
        asking?.dismiss()
        asking = AlertDialog.Builder(this)
            .setTitle(R.string.address_confirm_title)
            .setMessage(getString(R.string.address_confirm_body, normalised))
            .setNegativeButton(android.R.string.cancel, null)
            .setPositiveButton(R.string.connect) { _, _ -> if (!locked()) moveTo(normalised) }
            .setOnDismissListener { asking = null }
            .show()
        return null
    }

    override fun setTranscription(transcription: Transcription) {
        Settings.setTranscription(this, transcription)
        // Audio that waits is now transcribed, or sent, the new way.
        Uploads.schedule(this)
        pack = null
        notifyClient()
        checkPack()
    }

    override fun setLanguage(language: SpeechLanguage) {
        Settings.setLanguage(this, language)
        pack = null
        notifyClient()
        checkPack()
    }

    override fun checkSpeechPack() = checkPack()

    override fun downloadSpeechPack() {
        pack = SpeechPack.DOWNLOADING
        notifyClient()
        SpeechPacks.download(this, Settings.language(this)) { checkPack() }
    }

    override fun shared(): String? = shared

    override fun takeShared() {
        shared = null
    }

    override fun dismissVoiceNotes() {
        Settings.clearStoredIn(this)
        notifyClient()
    }

    override fun reload() {
        Settings.address(this)?.let { load(it, force = true) }
    }

    private fun locked(): Boolean = getSystemService(KeyguardManager::class.java).isKeyguardLocked

    companion object {
        /** The tab to show, from the recording's notification. */
        const val EXTRA_TAB = "tab"

        /** How long the client may take to say hello before Unreachable shows; the load goes on behind it. */
        private const val CONNECT_MILLIS = 15_000L

        /** How long a page that finished may take to say hello: the client says it as soon as its script runs. */
        private const val HELLO_GRACE_MILLIS = 5_000L
        private const val TAG = "Assistant"

        /** As much shared text as the composer is given: a page of an article, not a book. */
        private const val SHARED_CHARS = 20_000
        private const val TAB = "tab"
        private const val OVER_LOCK = "over-lock"
        private const val FROM_CLIENT = "from-client"
    }
}
