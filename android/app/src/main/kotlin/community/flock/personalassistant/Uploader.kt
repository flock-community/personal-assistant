package community.flock.personalassistant

import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI

/** What came of sending one voice note. */
enum class Sent {
    /** The backend stored the transcript, or heard nothing to store. The voice note can go. */
    ACKNOWLEDGED,

    /** The backend answered but could not take this voice note now. Send it again later; the next may go now. */
    LATER,

    /** The backend did not answer. Send it again later, and the others with it. */
    UNREACHABLE,

    /** The backend could not read this voice note. Sending it again gives the same answer. */
    REFUSED,
}

/**
 * Sends a voice note to the backend's `POST /voice-notes` (ADR 0056): its audio, or the transcript the phone made of it
 * (ADR 0057). Delivery is at-least-once: the capture id makes
 * a second arrival harmless (ADR 0010). Nothing of a voice note is logged. [stored] is told the Session the backend
 * stored a voice note in, so the client can offer to open it.
 */
class Uploader(private val address: String, private val stored: (sessionId: String) -> Unit = {}) {
    fun send(note: VoiceNote): Sent {
        val connection = try {
            URI("$address/voice-notes").toURL().openConnection() as HttpURLConnection
        } catch (_: Exception) {
            return Sent.UNREACHABLE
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
            connection.setRequestProperty(
                "Content-Type",
                if (note.isTranscript) "text/plain; charset=utf-8" else "audio/wav",
            )
            connection.setRequestProperty("Voice-Note-Id", note.id.toString())
            connection.setRequestProperty("Voice-Note-Authored-At", note.authoredAt.toString())
            connection.setFixedLengthStreamingMode(note.file.length())
            note.file.inputStream().use { body -> connection.outputStream.use { body.copyTo(it) } }
            when (connection.responseCode) {
                200 -> Sent.ACKNOWLEDGED.also { sessionId(connection)?.let(stored) }
                400, 413, 422 -> Sent.REFUSED
                in 500..599 -> Sent.LATER
                // A redirect or a 404 comes from something in front of the backend, or from no backend at all.
                else -> Sent.UNREACHABLE
            }
        } catch (_: IOException) {
            Sent.UNREACHABLE
        } finally {
            connection.disconnect()
        }
    }

    /**
     * The Session the backend minted for the voice note's transcript: the `sessionId` of its answer. Absent when
     * nothing was said in the audio, so nothing was stored; an answer the app cannot read is no Session either.
     */
    private fun sessionId(connection: HttpURLConnection): String? = try {
        // A receipt is a few dozen bytes: what a stranger in front of the backend answers is not read to its end.
        val answer = connection.inputStream.use { body ->
            val read = ByteArray(RECEIPT_BYTES)
            var length = 0
            while (length < read.size) length += body.read(read, length, read.size - length).takeIf { it > 0 } ?: break
            String(read, 0, length, Charsets.UTF_8)
        }
        // Not optString: on Android it reads a JSON null as "null".
        (JSONObject(answer).opt("sessionId") as? String)?.takeIf { id -> id.isNotEmpty() && id.all { it.isLetterOrDigit() || it == '-' } }
    } catch (_: IOException) {
        null
    } catch (_: JSONException) {
        null
    }

    companion object {
        private const val RECEIPT_BYTES = 4096

        /** The address as the uploader uses it, or null when it is not one a voice note may travel to. */
        fun normalise(address: String, allowHttp: Boolean = false): String? {
            val trimmed = address.trim().trimEnd('/')
            val uri = runCatching { URI(trimmed) }.getOrNull() ?: return null
            val scheme = uri.scheme?.lowercase()
            if (uri.host.isNullOrEmpty() || uri.rawUserInfo != null || !(scheme == "https" || (allowHttp && scheme == "http"))) return null
            return trimmed
        }
    }
}
