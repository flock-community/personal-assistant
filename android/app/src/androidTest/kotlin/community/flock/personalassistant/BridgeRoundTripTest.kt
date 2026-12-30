package community.flock.personalassistant

import android.content.Context
import android.content.Intent
import android.webkit.WebView
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * The bridge on a real WebView (ADR 0044): a page of the assistant's origin posts to the app and hears back, and a
 * frame of another origin inside it is given no bridge. The unit tests check the messages; this checks that they
 * travel. It needs a device or an emulator that is unlocked: `make android-device-test`.
 *
 * The assistant here is a server in the test, on localhost, which a debug build may load over plain HTTP.
 */
@RunWith(AndroidJUnit4::class)
class BridgeRoundTripTest {
    private val context: Context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var server: ServerSocket
    private lateinit var scenario: ActivityScenario<MainActivity>
    private val launch = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER).setClass(context, MainActivity::class.java)

    /** The client, as far as the bridge goes: it says hello, keeps what it hears, and holds a frame of another origin. */
    private fun page(port: Int) = """
        <!doctype html>
        <div id="root"></div>
        <iframe src="http://127.0.0.1:$port/frame"></iframe>
        <script>
          window.heard = [];
          window.frameSaw = null;
          addEventListener("message", (event) => { window.frameSaw = event.data; });
          const bridge = window.$BRIDGE;
          window.pageSaw = typeof bridge;
          window.call = (call, ...args) => bridge.postMessage(JSON.stringify({ call, args }));
          if (bridge) {
            bridge.onmessage = (event) => window.heard.push(JSON.parse(event.data));
            window.call("hello");
          }
        </script>
    """.trimIndent()

    /** 127.0.0.1 is another origin than localhost, though the same server answers. */
    private val frame = """<script>parent.postMessage(typeof window.$BRIDGE, "*");</script>"""

    @Before
    fun open() {
        server = ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"))
        val port = server.localPort
        thread(isDaemon = true, name = "test-assistant") {
            while (!server.isClosed) {
                val socket = runCatching { server.accept() }.getOrNull() ?: break
                socket.use {
                    val path = it.getInputStream().bufferedReader().readLine().orEmpty().split(' ').getOrElse(1) { "/" }
                    val body = (if (path.startsWith("/frame")) frame else page(port)).toByteArray()
                    val head = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: ${body.size}\r\nConnection: close\r\n\r\n"
                    it.getOutputStream().apply { write(head.toByteArray()); write(body); flush() }
                }
            }
        }
        context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().clear().commit()
        Settings.setAddress(context, "http://localhost:$port")
        scenario = ActivityScenario.launch(launch)
    }

    @After
    fun close() {
        scenario.close()
        server.close()
        context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().clear().commit()
    }

    /** What [script] gives in the client's page, as JSON text. */
    private fun inPage(script: String): String {
        val answered = CountDownLatch(1)
        var answer = "null"
        scenario.onActivity { activity ->
            activity.findViewById<WebView>(R.id.web).evaluateJavascript(script) {
                answer = it
                answered.countDown()
            }
        }
        assertTrue("the page did not answer", answered.await(10, TimeUnit.SECONDS))
        return answer
    }

    private fun waitFor(what: String, holds: () -> Boolean) {
        val until = System.currentTimeMillis() + 15_000
        while (System.currentTimeMillis() < until) {
            if (holds()) return
            Thread.sleep(100)
        }
        throw AssertionError("waited in vain for: $what")
    }

    private fun heard(): List<JSONObject> = JSONArray(inPage("window.heard || []")).let { all -> (0 until all.length()).map(all::getJSONObject) }

    @Test
    fun the_client_and_the_app_hear_each_other() {
        waitFor("the app's hello") { heard().any { it.has("hello") } }
        val hello = heard().first { it.has("hello") }
        assertEquals(Bridge.VERSION, hello.getJSONObject("hello").getInt("version"))
        assertEquals(Bridge.CALLS, hello.getJSONObject("hello").getJSONArray("calls").let { calls -> (0 until calls.length()).map(calls::getString) })
        assertEquals(Settings.address(context), hello.getJSONObject("phone").getString("address"))

        // A call of the client reaches the app.
        inPage("""window.call("setAssistantName", "Robin")""")
        waitFor("the name in the app's settings") { Settings.assistantName(context) == "Robin" }

        // What changes on the phone is posted to the client, unasked.
        inPage("""window.call("setTranscription", "phone")""")
        waitFor("the phone's settings in the page") {
            heard().lastOrNull { it.has("phone") }?.getJSONObject("phone")?.getString("transcription") == "phone"
        }
        assertEquals(Transcription.PHONE, Settings.transcription(context))

        // The client's look is what the app draws with from then on.
        inPage("""window.call("setLook", { theme: "gilded", colors: { page: "#f4f5f7ff" } })""")
        waitFor("the look in the app's settings") { Settings.palette(context)[Role.Page] == 0xFFF4F5F7.toInt() }
    }

    @Test
    fun a_frame_of_another_origin_gets_no_bridge() {
        waitFor("the frame's report") { inPage("window.frameSaw") != "null" }
        assertEquals("\"object\"", inPage("window.pageSaw"))
        assertEquals("\"undefined\"", inPage("window.frameSaw"))
    }

    @Test
    fun the_page_cannot_move_the_app_without_the_user() {
        waitFor("the app's hello") { heard().any { it.has("hello") } }
        val before = Settings.address(context)

        inPage("""window.call("setAddress", "https://elsewhere.example")""")
        inPage("""window.call("setAddress", "elsewhere")""")
        waitFor("the app's refusal") { heard().any { it.has("addressRefused") } }
        // The address that is one waits for the user's answer in the app's own dialog: nothing has moved.
        assertEquals(before, Settings.address(context))
    }

    @Test
    fun text_another_app_shares_reaches_the_client_once() {
        waitFor("the app's hello") { heard().any { it.has("hello") } }
        // As the share sheet does when the one screen is there already: the screen takes the intent.
        val share = Intent(Intent.ACTION_SEND).setClass(context, MainActivity::class.java).setType("text/plain")
            .putExtra(Intent.EXTRA_TEXT, "https://example.com/article")
        scenario.onActivity { activity -> InstrumentationRegistry.getInstrumentation().callActivityOnNewIntent(activity, share) }
        waitFor("the shared text in the page") { heard().any { it.optString("shared") == "https://example.com/article" } }

        // The client took it: what the app posts from then on holds it no more.
        inPage("""window.call("takeShared")""")
        inPage("""window.call("setLanguage", "en-US")""")
        waitFor("the phone's settings after the text was taken") {
            heard().last().let { it.has("phone") && !it.has("shared") && it.getJSONObject("phone").getString("language") == "en-US" }
        }
        // The scenario knows its screen by the intent that started it, and the screen now holds the share's.
        scenario.onActivity { activity -> activity.intent = launch }
    }

    @Test
    fun the_client_comes_back_after_its_renderer_is_gone() {
        waitFor("the app's hello") { heard().any { it.has("hello") } }
        lateinit var first: WebView
        scenario.onActivity { activity ->
            first = activity.findViewById(R.id.web)
            // Chromium's own way to crash a renderer.
            first.loadUrl("chrome://crash")
        }

        waitFor("a new WebView in the place of the dead one") {
            var replaced = false
            scenario.onActivity { activity -> replaced = activity.findViewById<WebView>(R.id.web) !== first }
            replaced
        }
        // The app is still there, the client loaded again, and the bridge is on the new page.
        waitFor("the app's hello on the new page") { heard().any { it.has("hello") } }
        assertEquals("\"object\"", inPage("window.pageSaw"))
    }

    private companion object {
        const val BRIDGE = Bridge.NAME
    }
}
