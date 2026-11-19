package community.flock.personalassistant

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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
    private val contract = JSONObject(File(contractDir, "contract.json").readText())
    private val messages = JSONObject(File(contractDir, "messages.json").readText())

    private fun JSONArray.strings(): List<String> = (0 until length()).map(::getString)

    private fun JSONArray.objects(): List<JSONObject> = (0 until length()).map(::getJSONObject)

    /** JSON as plain values, so two documents compare whatever the order of their keys. */
    private fun plain(json: Any?): Any? = when (json) {
        is JSONObject -> json.keys().asSequence().associateWith { plain(json.get(it)) }
        is JSONArray -> (0 until json.length()).map { plain(json.get(it)) }
        JSONObject.NULL -> null
        is Number -> json.toDouble()
        else -> json
    }

    private fun plain(json: String): Any? = plain(JSONObject(json))

    private val settings = PhoneSettings(
        address = "https://laptop.tailnet.ts.net",
        transcription = Transcription.PHONE,
        language = SpeechLanguage.ENGLISH,
        languages = listOf(SpeechLanguage.DUTCH to "Nederlands", SpeechLanguage.ENGLISH to "English"),
        speechPack = SpeechPack.AVAILABLE,
        waiting = 2,
        refused = 1,
        untranscribed = 0,
        recording = false,
        storedIn = listOf("0120e451-e735-4902-af59-5721e1c280a4"),
    )

    /** The screen, as far as the bridge sees it: it writes down what it was asked. */
    private inner class Host(private val refuses: String? = null, private val shared: String? = null) : BridgeHost {
        val asked = mutableListOf<Pair<String, Any?>>()

        override fun recordVoiceNote(reactor: ReactorPlace?) { asked += "recordVoiceNote" to reactor }
        override fun openVoiceNotes(reactor: ReactorPlace?) { asked += "openVoiceNotes" to reactor }
        override fun setLook(palette: Palette) { asked += "setLook" to palette }
        override fun setAssistantName(name: String) { asked += "setAssistantName" to name }
        override fun setAddress(address: String): String? = refuses.also { asked += "setAddress" to address }
        override fun setTranscription(transcription: Transcription) { asked += "setTranscription" to transcription }
        override fun setLanguage(language: SpeechLanguage) { asked += "setLanguage" to language }
        override fun checkSpeechPack() { asked += "checkSpeechPack" to null }
        override fun downloadSpeechPack() { asked += "downloadSpeechPack" to null }
        override fun reload() { asked += "reload" to null }
        override fun dismissVoiceNotes() { asked += "dismissVoiceNotes" to null }
        override fun shared(): String? = shared
        override fun takeShared() { asked += "takeShared" to null }
        override fun phoneSettings(): PhoneSettings = settings
    }

    private fun call(name: String, vararg args: Any?): String =
        JSONObject().put("call", name).put("args", JSONArray(args.toList())).toString()

    @Test
    fun `the bridge has the contract's name, version and calls`() {
        assertEquals(contract.getString("global"), Bridge.NAME)
        assertEquals(contract.getInt("version"), Bridge.VERSION)
        assertEquals(contract.getJSONArray("calls").strings(), Bridge.CALLS)
    }

    @Test
    fun `the app knows every value the client sends or shows`() {
        assertEquals(contract.getJSONArray("transcriptions").strings(), Transcription.entries.map { it.key })
        assertEquals(contract.getJSONArray("speechPacks").strings(), SpeechPack.entries.map { it.name.lowercase() })
        assertEquals(contract.getJSONArray("lookColors").strings(), Role.entries.map { it.key })
    }

    @Test
    fun `the app does what each of the client's messages asks`() {
        val host = Host()
        val bridge = Bridge(host)
        val fromClient = messages.getJSONArray("fromClient").objects()
        fromClient.forEach { bridge.receive(it.toString()) }

        // Every call but the hello, which asks nothing of the screen.
        assertEquals(fromClient.map { it.getString("call") } - "hello", host.asked.map { it.first })
        assertEquals((Bridge.CALLS - "hello").sorted(), host.asked.map { it.first }.sorted())
        val asked = host.asked.toMap()
        assertEquals(ReactorPlace(top = 120.5f, size = 176f), asked["recordVoiceNote"])
        assertNull(asked["openVoiceNotes"])
        assertEquals("Milo", asked["setAssistantName"])
        assertEquals("https://desk.tailnet.ts.net", asked["setAddress"])
        assertEquals(Transcription.PHONE, asked["setTranscription"])
        assertEquals(SpeechLanguage.ENGLISH, asked["setLanguage"])
    }

    @Test
    fun `the app draws with every colour of the look the client sends`() {
        val host = Host()
        val setLook = messages.getJSONArray("fromClient").objects().single { it.getString("call") == "setLook" }
        Bridge(host).receive(setLook.toString())

        val palette = host.asked.single().second as Palette
        val sent = setLook.getJSONArray("args").getJSONObject(0).getJSONObject("colors")
        assertEquals(Role.entries.map { it.key }.sorted(), sent.keys().asSequence().toList().sorted())
        for (role in Role.entries) assertEquals(role.key, sent.getString(role.key), Palette.css(palette[role]))
        // The example is the client's light theme, and none of its colours is the default's by accident of a typo.
        assertTrue(palette.light)
        assertEquals(0xFFF4F5F7.toInt(), palette[Role.Page])
        assertEquals(0x5C8A93A3, palette[Role.Line])
    }

    @Test
    fun `the hello says the version, the calls and the phone's settings, as the client reads them`() {
        val expected = messages.getJSONObject("fromApp").getJSONObject("hello")
        assertEquals(plain(expected), plain(Bridge(Host()).receive(call("hello"))!!))
        assertEquals(plain(File(contractDir, "phone-settings.json").readText()), plain(expected.getJSONObject("phone")))
    }

    @Test
    fun `the phone's settings are posted as the client reads them`() {
        val posted = JSONObject(Bridge(Host()).phone())
        assertEquals(listOf("phone"), posted.keys().asSequence().toList())
        assertEquals(File(contractDir, "phone-settings.json").readText().trim(), settings.json())
        assertEquals(plain(settings.json()), plain(posted.getJSONObject("phone")))
    }

    @Test
    fun `text that was shared to the app is posted with the phone's settings, until the client took it`() {
        val expected = messages.getJSONObject("fromApp").getJSONObject("shared")
        val bridge = Bridge(Host(shared = expected.getString("shared")))
        assertEquals(plain(expected), plain(bridge.phone()))
        assertEquals(expected.getString("shared"), JSONObject(bridge.receive(call("hello"))!!).getString("shared"))
        // Nothing shared: the key is not there.
        assertEquals(listOf("phone"), JSONObject(Bridge(Host()).phone()).keys().asSequence().toList())
    }

    @Test
    fun `shared text waits for the unlock`() {
        val hello = JSONObject(Bridge(Host(shared = "a thought")).receive(call("hello"), readOnly = true)!!)
        assertEquals(listOf("hello", "phone"), hello.keys().asSequence().toList().sorted())
    }

    @Test
    fun `an address the app does not take comes back with the reason`() {
        val expected = messages.getJSONObject("fromApp").getJSONObject("addressRefused")
        val answer = Bridge(Host(refuses = "Enter an https address.")).receive(call("setAddress", "laptop"))
        assertEquals(plain(expected), plain(answer!!))
    }

    @Test
    fun `an address the app takes is answered with nothing`() {
        val host = Host()
        assertNull(Bridge(host).receive(call("setAddress", "https://desk.tailnet.ts.net")))
        assertEquals(listOf("setAddress" to "https://desk.tailnet.ts.net"), host.asked)
    }

    @Test
    fun `on a locked phone only the hello is answered`() {
        val host = Host()
        val bridge = Bridge(host)
        messages.getJSONArray("fromClient").objects().forEach { message ->
            val answer = bridge.receive(message.toString(), readOnly = true)
            assertEquals(message.getString("call") == "hello", answer != null)
        }
        assertEquals(emptyList<Pair<String, Any?>>(), host.asked)
    }

    @Test
    fun `a message the app cannot read, or a call it does not know, does nothing`() {
        val host = Host()
        val bridge = Bridge(host)
        for (message in listOf("", "not json", "[]", "{}", """{"call":7}""", call("eraseEverything"), """{"call":"reload","args":"no"}""")) {
            runCatching { bridge.receive(message) }.onFailure { throw AssertionError("threw on $message", it) }
        }
        // Arguments that are no list are no arguments: the call itself is still one the app knows.
        assertEquals(listOf<Pair<String, Any?>>("reload" to null), host.asked)
    }

    @Test
    fun `the app takes a name of 40 characters, as the backend counts them`() {
        // crates/domain/src/context/framing.rs: 1 to 40 chars, each a code point. Each of these is two UTF-16 units.
        val host = Host()
        val bridge = Bridge(host)
        val longest = "🦊".repeat(40)
        bridge.receive(call("setAssistantName", "  $longest  "))
        bridge.receive(call("setAssistantName", "🦊".repeat(41)))
        bridge.receive(call("setAssistantName", "   "))
        bridge.receive(call("setAssistantName", "two\nlines"))
        bridge.receive(call("setAssistantName"))
        assertEquals(listOf("setAssistantName" to longest), host.asked)
    }

    @Test
    fun `a look without colours, or a reactor without a size, is not one`() {
        val host = Host()
        val bridge = Bridge(host)
        bridge.receive(call("setLook", "gilded"))
        bridge.receive(call("setLook", JSONObject().put("theme", "gilded")))
        bridge.receive(call("recordVoiceNote", JSONObject().put("top", 12)))
        bridge.receive(call("openVoiceNotes", JSONObject().put("top", 12).put("size", 0)))
        assertEquals(listOf<Pair<String, Any?>>("recordVoiceNote" to null, "openVoiceNotes" to null), host.asked)
    }
}
