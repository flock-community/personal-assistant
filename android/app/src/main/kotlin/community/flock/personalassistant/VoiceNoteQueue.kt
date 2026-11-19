package community.flock.personalassistant

import android.content.Context
import java.io.File
import java.time.Instant
import java.util.UUID

/** The queue of this app's voice notes, in its private storage. */
fun Context.voiceNoteQueue(): VoiceNoteQueue = VoiceNoteQueue(File(filesDir, "voice-notes"))

/**
 * A recorded voice note that waits on this phone. [id] is the capture id the backend stores it under once. Its file
 * holds the audio, or the transcript once the phone transcribed it (ADR 0035).
 */
data class VoiceNote(val id: UUID, val authoredAt: Instant, val file: File) {
    val isTranscript: Boolean
        get() = file.name.endsWith(VoiceNoteQueue.TRANSCRIPT) || file.name.endsWith(VoiceNoteQueue.REFUSED_TRANSCRIPT)
}

/**
 * The capture buffer of voice notes (ADR 0010, ADR 0034): one WAV file per voice note in a directory private to the
 * app. A file is there from the first sample and is deleted when the backend acknowledges it. The file name carries
 * the capture time and the capture id: `<epoch millis>-<uuid>.<state>`.
 *
 * - `.part`: being recorded, or cut off before it was finished.
 * - `.wav`: waiting to be sent, or, with transcription on the phone, to be transcribed.
 * - `.text`: the transcript the phone made of it, waiting to be sent; the audio is gone (ADR 0035).
 * - `.untranscribed`: the phone could not transcribe it. Kept until the user tries again or deletes it.
 * - `.refused`, `.refused-text`: the backend could not read it. Kept until the user sends it again or deletes it.
 */
class VoiceNoteQueue(private val directory: File) {
    init {
        directory.mkdirs()
    }

    /** The file a new recording writes to. */
    fun begin(authoredAt: Instant, id: UUID = UUID.randomUUID()): File =
        File(directory, "${authoredAt.toEpochMilli()}-$id$PART")

    /** The recording is complete: it waits to be sent. A recording without a sample is dropped. */
    fun commit(part: File): VoiceNote? {
        if (part.length() <= Wav.HEADER_BYTES) {
            part.delete()
            return null
        }
        val waiting = part.withState(WAITING)
        return if (part.renameTo(waiting)) parse(waiting, WAITING) else null
    }

    /**
     * Makes every recording that was cut off a voice note that waits to be sent. Call it only while nothing records:
     * at the start of the process.
     */
    fun recover() {
        files(PART).forEach { part ->
            if (part.length() > Wav.HEADER_BYTES) Wav.repair(part)
            commit(part)
        }
    }

    /**
     * The voice notes that wait to be sent, audio and transcripts, oldest first. Audio the phone already transcribed
     * is left out: a crash can leave it behind for a moment.
     */
    fun waiting(): List<VoiceNote> {
        val transcripts = notes(TRANSCRIPT)
        val transcribed = transcripts.mapTo(mutableSetOf()) { it.id }
        return (notes(WAITING).filter { it.id !in transcribed } + transcripts).sortedBy { it.authoredAt }
    }

    /** How many voice notes the phone holds, by what they wait for. */
    data class Counts(val waiting: Int, val refused: Int, val untranscribed: Int)

    /** The counts the screen and the client show, from one listing of the directory. */
    fun counts(): Counts {
        val names = directory.list().orEmpty()
        fun ids(state: String) = names.filter { it.endsWith(state) }.mapNotNull { id(it.removeSuffix(state)) }
        val transcripts = ids(TRANSCRIPT)
        return Counts(
            // Audio the phone already transcribed is left out, as in waiting().
            waiting = (ids(WAITING).toSet() - transcripts.toSet()).size + transcripts.size,
            refused = ids(REFUSED).size + ids(REFUSED_TRANSCRIPT).size,
            untranscribed = ids(UNTRANSCRIBED).size,
        )
    }

    /** The voice notes whose audio waits, for the phone to transcribe. */
    fun audio(): List<VoiceNote> = waiting().filter { !it.isTranscript }

    /** The phone transcribed [note]: the transcript waits to be sent in its place, and the audio is deleted. */
    fun transcribed(note: VoiceNote, text: String): VoiceNote? {
        val writing = File(directory, note.file.name.substringBefore('.') + WRITING)
        writing.writeText(text, Charsets.UTF_8)
        val transcript = note.file.withState(TRANSCRIPT)
        if (!writing.renameTo(transcript)) {
            writing.delete()
            return null
        }
        note.file.delete()
        return parse(transcript, TRANSCRIPT)
    }

    fun untranscribed(): List<VoiceNote> = notes(UNTRANSCRIBED)

    fun setAside(note: VoiceNote) {
        note.file.renameTo(note.file.withState(UNTRANSCRIBED))
    }

    fun retryUntranscribed() {
        files(UNTRANSCRIBED).forEach { it.renameTo(it.withState(WAITING)) }
    }

    fun deleteUntranscribed() {
        files(UNTRANSCRIBED).forEach { it.delete() }
    }

    fun refused(): List<VoiceNote> = (notes(REFUSED) + notes(REFUSED_TRANSCRIPT)).sortedBy { it.authoredAt }

    fun refuse(note: VoiceNote) {
        note.file.renameTo(note.file.withState(if (note.isTranscript) REFUSED_TRANSCRIPT else REFUSED))
    }

    fun retryRefused() {
        files(REFUSED).forEach { it.renameTo(it.withState(WAITING)) }
        files(REFUSED_TRANSCRIPT).forEach { it.renameTo(it.withState(TRANSCRIPT)) }
    }

    fun deleteRefused() {
        (files(REFUSED) + files(REFUSED_TRANSCRIPT)).forEach { it.delete() }
    }

    fun delete(note: VoiceNote) {
        note.file.delete()
    }

    private fun notes(state: String): List<VoiceNote> =
        files(state).mapNotNull { parse(it, state) }.sortedBy { it.authoredAt }

    private fun files(state: String): List<File> =
        directory.listFiles { file -> file.name.endsWith(state) }?.toList().orEmpty()

    private fun parse(file: File, state: String): VoiceNote? {
        val name = file.name.removeSuffix(state)
        val millis = name.substringBefore('-').toLongOrNull() ?: return null
        return VoiceNote(id(name) ?: return null, Instant.ofEpochMilli(millis), file)
    }

    /** The capture id in a file's name without its state, `<epoch millis>-<uuid>`; null when the name is not one. */
    private fun id(name: String): UUID? {
        name.substringBefore('-').toLongOrNull() ?: return null
        return runCatching { UUID.fromString(name.substringAfter('-')) }.getOrNull()
    }

    /** The name before the state is `<epoch millis>-<uuid>`, without a dot. */
    private fun File.withState(state: String): File =
        File(parentFile, name.substringBefore('.') + state)

    companion object {
        private const val PART = ".part"
        private const val WAITING = ".wav"
        const val TRANSCRIPT = ".text"
        private const val WRITING = ".text-part"
        private const val UNTRANSCRIBED = ".untranscribed"
        private const val REFUSED = ".refused"
        const val REFUSED_TRANSCRIPT = ".refused-text"
    }
}
