package community.flock.personalassistant

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI

/** What came of sending one voice note. */
enum class Sent {
    /** The backend stored the transcript, or heard nothing to store. The voice note can go. */
    ACKNOWLEDGED,

    /** The backend or its transcription was not reachable. Send it again later. */
    LATER,

    /** The backend could not read this voice note. Sending it again gives the same answer. */
    REFUSED,
}

/**
 * Sends a voice note to the backend's `POST /voice-notes` (ADR 0034). Delivery is at-least-once: the capture id makes
 * a second arrival harmless (ADR 0010). Nothing of a voice note is logged.
 */
class Uploader(private val address: String) {
    fun send(note: VoiceNote): Sent {
        val connection = try {
            URI("$address/voice-notes").toURL().openConnection() as HttpURLConnection
        } catch (_: Exception) {
            return Sent.LATER
        }
        return try {
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.connectTimeout = 10_000
            // The backend answers after it transcribed: minutes for a long voice note on a small machine. Its own
            // transcription gives up after 15 minutes (WhisperServer); wait longer than that, so the phone hears the
            // answer instead of sending again a voice note the backend has stored.
            connection.readTimeout = 20 * 60_000
            connection.instanceFollowRedirects = false
            connection.setRequestProperty("Content-Type", "audio/wav")
            connection.setRequestProperty("Voice-Note-Id", note.id.toString())
            connection.setRequestProperty("Voice-Note-Authored-At", note.authoredAt.toString())
            connection.setFixedLengthStreamingMode(note.file.length())
            note.file.inputStream().use { audio -> connection.outputStream.use { audio.copyTo(it) } }
            when (connection.responseCode) {
                200 -> Sent.ACKNOWLEDGED
                400, 413, 422 -> Sent.REFUSED
                else -> Sent.LATER
            }
        } catch (_: IOException) {
            Sent.LATER
        } finally {
            connection.disconnect()
        }
    }

    companion object {
        /** The address as the uploader uses it, or null when it is not one a voice note may travel to. */
        fun normalise(address: String, allowHttp: Boolean = false): String? {
            val trimmed = address.trim().trimEnd('/')
            val uri = runCatching { URI(trimmed) }.getOrNull() ?: return null
            val scheme = uri.scheme?.lowercase()
            if (uri.host.isNullOrEmpty() || !(scheme == "https" || (allowHttp && scheme == "http"))) return null
            return trimmed
        }
    }
}
