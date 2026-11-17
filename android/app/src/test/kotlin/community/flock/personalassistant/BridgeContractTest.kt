package community.flock.personalassistant

import android.webkit.JavascriptInterface
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The app's half of the bridge contract with the web client (client/src/ui/android-bridge/README.md). The client's
 * half is android.contract.test.tsx and e2e/android.spec.ts. A change on one side that the other does not follow
 * fails here or there.
 */
class BridgeContractTest {
    /** Gradle runs the unit tests in android/app. */
    private val contractDir = File("../../client/src/ui/android-bridge")
    private val contract = File(contractDir, "contract.json").readText()

    private fun string(key: String): String =
        Regex("\"$key\"\\s*:\\s*\"([^\"]*)\"").find(contract)?.groupValues?.get(1) ?: error("contract.json has no $key")

    private fun list(key: String): List<String> {
        val list = Regex("\"$key\"\\s*:\\s*\\[([^\\]]*)]").find(contract)?.groupValues?.get(1) ?: error("contract.json has no $key")
        return Regex("\"([^\"]+)\"").findAll(list).map { it.groupValues[1] }.toList()
    }

    @Test
    fun `the bridge and its event have the contract's names`() {
        assertEquals(string("global"), MainActivity.BRIDGE)
        assertEquals(string("changedEvent"), MainActivity.CHANGED_EVENT)
    }

    @Test
    fun `the bridge offers exactly the contract's methods to the page`() {
        val bridge = Class.forName("community.flock.personalassistant.MainActivity\$Bridge")
        val offered = bridge.declaredMethods
            .filter { it.isAnnotationPresent(JavascriptInterface::class.java) }
            .map { it.name }
        assertEquals(list("methods").sorted(), offered.sorted())
    }

    @Test
    fun `phoneSettings writes the JSON the client reads`() {
        val settings = PhoneSettings(
            address = "https://laptop.tailnet.ts.net",
            transcription = Transcription.PHONE,
            language = SpeechLanguage.ENGLISH,
            languages = listOf(SpeechLanguage.DUTCH to "Nederlands", SpeechLanguage.ENGLISH to "English"),
            speechPack = SpeechPack.AVAILABLE,
            waiting = 2,
            refused = 1,
            untranscribed = 0,
            recording = false,
        )
        assertEquals(File(contractDir, "phone-settings.json").readText().trim(), settings.json())
    }

    @Test
    fun `the app knows every value the client sends or shows`() {
        assertEquals(list("transcriptions"), Transcription.entries.map { it.key })
        assertEquals(list("speechPacks"), SpeechPack.entries.map { it.name.lowercase() })
        assertEquals(list("themes"), HudTheme.entries.map { it.key })
    }

    /**
     * A MainActivity made without its constructor, showing the client. The unit tests have no Android, so the first
     * Android call of the code a test runs throws, and its stack trace shows which code ran.
     */
    private fun activityShowingTheClient(): MainActivity {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        val activity = unsafe.javaClass.getMethod("allocateInstance", Class::class.java)
            .invoke(unsafe, MainActivity::class.java) as MainActivity
        MainActivity::class.java.getDeclaredField("clientShown").apply { isAccessible = true }.setBoolean(activity, true)
        return activity
    }

    /** Runs what the bridge's [call] posts to the main thread, with [text] as its argument; returns what it threw. */
    private fun runPosted(call: String, text: String): Throwable? {
        val activity = activityShowingTheClient()
        val bridgeClass = Class.forName("community.flock.personalassistant.MainActivity\$Bridge")
        val bridge = bridgeClass.getDeclaredConstructor(MainActivity::class.java).apply { isAccessible = true }.newInstance(activity)
        val posted = bridgeClass.declaredMethods.single { it.name.startsWith("$call\$lambda") }.apply { isAccessible = true }
        val args = posted.parameterTypes.map { type ->
            when (type) { String::class.java -> text; bridgeClass -> bridge; else -> activity }
        }
        return runCatching { posted.invoke(null, *args.toTypedArray()) }.exceptionOrNull()?.cause
    }

    @Test
    fun `an address the client connects to is taken by the activity`() {
        val frames = runPosted("setAddress", "https://desk.tailnet.ts.net")?.stackTrace.orEmpty()
        val posted = frames.indexOfFirst { it.methodName.startsWith("setAddress\$lambda") }
        val called = frames.getOrNull(posted - 1)?.let { "${it.className.substringAfterLast('.')}.${it.methodName}" }
        assertNotEquals("the posted action hands the address back to the bridge", "MainActivity\$Bridge.setAddress", called)
    }

    @Test
    fun `the app takes a name of 40 characters, as the backend counts them`() {
        // crates/domain/src/context/framing.rs: 1 to 40 chars, each a code point. Each of these is two UTF-16 units.
        val name = "🦊".repeat(40)
        val frames = runPosted("setAssistantName", name)?.stackTrace.orEmpty()
        // A name the app takes goes on to its settings.
        assertTrue("the app drops a name the backend allows", frames.any { it.className == Settings::class.java.name })
    }
}
