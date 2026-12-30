package community.flock.personalassistant

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Where the client draws the cold open's reactor, in CSS pixels of its viewport: a CSS pixel is a dp. */
data class ReactorPlace(val top: Float, val size: Float)

/** What the client may ask of the app (ADR 0044). The screen does it; [Bridge] reads the messages. */
interface BridgeHost {
    /** Starts a voice note in the Voice notes view, as the side button does; the client comes back once it is saved. */
    fun recordVoiceNote(reactor: ReactorPlace?)

    fun openVoiceNotes(reactor: ReactorPlace?)

    /** The client's look: the Voice notes view and the system bars wear it. */
    fun setLook(palette: Palette)

    /** The assistant's name, for the header of the Voice notes view. */
    fun setAssistantName(name: String)

    /** Asks the user whether the app moves to [address]. Returns why the app does not take it, or null. */
    fun setAddress(address: String): String?

    fun setTranscription(transcription: Transcription)

    fun setLanguage(language: SpeechLanguage)

    fun checkSpeechPack()

    fun downloadSpeechPack()

    /** Loads the client again. */
    fun reload()

    /** The client showed the Sessions of the voice notes the backend stored: the app forgets them. */
    fun dismissVoiceNotes()

    /** Text another app shared to this one, which the client has not taken yet; null when there is none. */
    fun shared(): String?

    /** The client put the shared text in its composer: the app forgets it. */
    fun takeShared()

    fun phoneSettings(): PhoneSettings
}

/**
 * The app's side of the bridge to the web client (client/src/ui/android-bridge/README.md): JSON messages, so an app and
 * a client of different ages understand each other. The client posts `{"call", "args"}`; the app posts its state. The
 * app says in its hello which calls it knows, and drops a message it cannot read or a call it does not know.
 *
 * Which page may post at all is not decided here: the WebView offers the bridge to the assistant's origin only.
 */
class Bridge(private val host: BridgeHost) {
    /**
     * Does what [message] asks. Returns what to post back to the client, or null. [readOnly], on a locked phone: only
     * the hello is answered, which changes nothing.
     */
    fun receive(message: String, readOnly: Boolean = false): String? {
        val (call, args) = try {
            val json = JSONObject(message)
            json.getString("call") to (json.optJSONArray("args") ?: JSONArray())
        } catch (_: JSONException) {
            return null
        }
        if (call == "hello") return hello(withShared = !readOnly)
        if (readOnly) return null
        when (call) {
            "recordVoiceNote" -> host.recordVoiceNote(reactor(args))
            "openVoiceNotes" -> host.openVoiceNotes(reactor(args))
            "setLook" -> look(args)?.let(host::setLook)
            "setAssistantName" -> name(args.optString(0))?.let(host::setAssistantName)
            "setAddress" -> return host.setAddress(args.optString(0))?.let(::addressRefused)
            "setTranscription" -> host.setTranscription(Transcription.resolve(args.optString(0)))
            "setLanguage" -> host.setLanguage(SpeechLanguage.resolve(args.optString(0)))
            "checkSpeechPack" -> host.checkSpeechPack()
            "downloadSpeechPack" -> host.downloadSpeechPack()
            "reload" -> host.reload()
            "dismissVoiceNotes" -> host.dismissVoiceNotes()
            "takeShared" -> host.takeShared()
        }
        return null
    }

    /**
     * The app's version of the bridge and the calls it knows, with the phone's settings. Not [withShared] on a locked
     * phone: shared text is the user's own, and waits for the unlock.
     */
    fun hello(withShared: Boolean = true): String {
        val calls = CALLS.joinToString(",") { PhoneSettings.quote(it) }
        return """{"hello":{"version":$VERSION,"calls":[$calls]},${state(withShared)}}"""
    }

    /** The phone's settings and voice notes, and text that was shared to the app: posted when one changed. */
    fun phone(): String = "{${state(withShared = true)}}"

    private fun state(withShared: Boolean): String {
        val shared = host.shared()?.takeIf { withShared }?.let { ""","shared":${PhoneSettings.quote(it)}""" }.orEmpty()
        return """"phone":${host.phoneSettings().json()}$shared"""
    }

    private fun addressRefused(why: String): String = """{"addressRefused":${PhoneSettings.quote(why)}}"""

    private fun reactor(args: JSONArray): ReactorPlace? {
        val place = args.optJSONObject(0) ?: return null
        val top = place.optDouble("top")
        val size = place.optDouble("size")
        return if (top.isFinite() && size.isFinite() && size > 0) ReactorPlace(top.toFloat(), size.toFloat()) else null
    }

    private fun look(args: JSONArray): Palette? {
        val colors = args.optJSONObject(0)?.optJSONObject("colors") ?: return null
        return Palette.of(colors.keys().asSequence().associateWith { colors.optString(it) })
    }

    /** The backend allows 1 to 40 characters on one line, each a code point; anything else is not a name. */
    private fun name(given: String): String? {
        val name = given.trim()
        val fits = name.isNotEmpty() && name.codePointCount(0, name.length) <= 40 && name.none { it.isISOControl() }
        return name.takeIf { fits }
    }

    companion object {
        /** The bridge's name on window, its version and its calls: client/src/ui/android-bridge/contract.json. */
        const val NAME = "PersonalAssistantAndroid"
        const val VERSION = 2
        val CALLS = listOf(
            "checkSpeechPack",
            "dismissVoiceNotes",
            "downloadSpeechPack",
            "hello",
            "openVoiceNotes",
            "recordVoiceNote",
            "reload",
            "setAddress",
            "setAssistantName",
            "setLanguage",
            "setLook",
            "setTranscription",
            "takeShared",
        )
    }
}
