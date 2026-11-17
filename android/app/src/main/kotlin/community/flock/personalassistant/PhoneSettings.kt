package community.flock.personalassistant

/**
 * The settings of this phone as the web client reads them over the bridge (ADR 0044), for the This phone section of
 * its Settings page. One JSON object: the address, where a voice note becomes text, the language and its speech pack,
 * and the counts of the voice notes the phone holds.
 */
data class PhoneSettings(
    val address: String?,
    val transcription: Transcription,
    val language: SpeechLanguage,
    val languages: List<Pair<SpeechLanguage, String>>,
    /** Null until the phone has checked the pack of [language]. */
    val speechPack: SpeechPack?,
    val waiting: Int,
    val refused: Int,
    val untranscribed: Int,
    val recording: Boolean,
    /** The Sessions the backend stored voice notes in, oldest first, that the client has not shown yet. */
    val storedIn: List<String> = emptyList(),
) {
    fun json(): String = buildString {
        append('{')
        append("\"address\":").append(address?.let(::quote) ?: "null")
        append(",\"transcription\":").append(quote(transcription.key))
        append(",\"language\":").append(quote(language.tag))
        append(",\"languages\":[")
        languages.forEachIndexed { index, (choice, label) ->
            if (index > 0) append(',')
            append("{\"tag\":").append(quote(choice.tag)).append(",\"label\":").append(quote(label)).append('}')
        }
        append(']')
        append(",\"speechPack\":").append(speechPack?.let { quote(it.name.lowercase()) } ?: "null")
        append(",\"waiting\":").append(waiting)
        append(",\"refused\":").append(refused)
        append(",\"untranscribed\":").append(untranscribed)
        append(",\"recording\":").append(recording)
        append(",\"storedIn\":[").append(storedIn.joinToString(",", transform = ::quote)).append(']')
        append('}')
    }

    companion object {
        fun quote(text: String): String = buildString {
            append('"')
            for (char in text) {
                when {
                    char == '"' -> append("\\\"")
                    char == '\\' -> append("\\\\")
                    char < ' ' || char == ' ' || char == ' ' -> append("\\u%04x".format(char.code))
                    else -> append(char)
                }
            }
            append('"')
        }
    }
}
