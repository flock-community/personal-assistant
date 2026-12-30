package community.flock.personalassistant

import android.content.Context

/** The settings of the app, changed only while the phone is unlocked. */
object Settings {
    private const val ADDRESS = "address"
    private const val LOOK = "look"
    private const val TRANSCRIPTION = "transcription"
    private const val LANGUAGE = "language"
    private const val ASSISTANT_NAME = "assistant-name"
    private const val STORED_IN = "stored-in"

    /** As many Sessions of voice notes as the client is offered: the newest. */
    private const val STORED_KEPT = 5

    private fun preferences(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun address(context: Context): String? = preferences(context).getString(ADDRESS, null)

    fun setAddress(context: Context, address: String) {
        preferences(context).edit().putString(ADDRESS, address).apply()
    }

    /** The client's look, as it last sent it (Palette): the Voice notes view wears it, also before the client loads. */
    fun palette(context: Context): Palette = Palette.stored(preferences(context).getString(LOOK, null))

    fun setPalette(context: Context, palette: Palette) {
        preferences(context).edit().putString(LOOK, palette.stored()).apply()
    }

    /** The assistant's name (ADR 0055), as the client last told it; null until it has. */
    fun assistantName(context: Context): String? = preferences(context).getString(ASSISTANT_NAME, null)

    fun setAssistantName(context: Context, name: String) {
        preferences(context).edit().putString(ASSISTANT_NAME, name).apply()
    }

    /**
     * The Sessions the backend stored voice notes in, oldest first, that the client has not shown yet: it offers to
     * open the newest. An id of a Session says nothing of what was said.
     */
    fun storedIn(context: Context): List<String> =
        preferences(context).getString(STORED_IN, null).orEmpty().split(',').filter { it.isNotEmpty() }

    @Synchronized
    fun addStoredIn(context: Context, sessionId: String) {
        val sessions = (storedIn(context) - sessionId + sessionId).takeLast(STORED_KEPT)
        preferences(context).edit().putString(STORED_IN, sessions.joinToString(",")).apply()
    }

    @Synchronized
    fun clearStoredIn(context: Context) {
        preferences(context).edit().remove(STORED_IN).apply()
    }

    /** Where a voice note becomes text: on the laptop, the default, or on this phone (ADR 0057). */
    fun transcription(context: Context): Transcription =
        Transcription.resolve(preferences(context).getString(TRANSCRIPTION, null))

    fun setTranscription(context: Context, transcription: Transcription) {
        preferences(context).edit().putString(TRANSCRIPTION, transcription.key).apply()
    }

    /** The language the phone transcribes in. */
    fun language(context: Context): SpeechLanguage = SpeechLanguage.resolve(preferences(context).getString(LANGUAGE, null))

    fun setLanguage(context: Context, language: SpeechLanguage) {
        preferences(context).edit().putString(LANGUAGE, language.tag).apply()
    }
}
