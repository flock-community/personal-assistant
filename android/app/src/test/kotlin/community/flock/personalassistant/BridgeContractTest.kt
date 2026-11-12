package community.flock.personalassistant

import android.webkit.JavascriptInterface
import org.junit.Assert.assertEquals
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
}
