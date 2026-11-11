package community.flock.personalassistant

import java.io.File
import java.time.Instant
import java.util.UUID

/** A recorded voice note that waits on this phone. [id] is the capture id the backend stores it under once. */
data class VoiceNote(val id: UUID, val authoredAt: Instant, val file: File)

/**
 * The capture buffer of voice notes (ADR 0010, ADR 0034): one WAV file per voice note in a directory private to the
 * app. A file is there from the first sample and is deleted when the backend acknowledges it. The file name carries
 * the capture time and the capture id: `<epoch millis>-<uuid>.<state>`.
 *
 * - `.part`: being recorded, or cut off before it was finished.
 * - `.wav`: waiting to be sent.
 * - `.refused`: the backend could not read it. Kept until the user sends it again or deletes it.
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

    /** The voice notes that wait to be sent, oldest first. */
    fun waiting(): List<VoiceNote> = notes(WAITING)

    fun refused(): List<VoiceNote> = notes(REFUSED)

    fun refuse(note: VoiceNote) {
        note.file.renameTo(note.file.withState(REFUSED))
    }

    fun retryRefused() {
        files(REFUSED).forEach { it.renameTo(it.withState(WAITING)) }
    }

    fun deleteRefused() {
        files(REFUSED).forEach { it.delete() }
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
        val id = runCatching { UUID.fromString(name.substringAfter('-')) }.getOrNull() ?: return null
        return VoiceNote(id, Instant.ofEpochMilli(millis), file)
    }

    private fun File.withState(state: String): File =
        File(parentFile, name.substringBeforeLast('.') + state)

    private companion object {
        const val PART = ".part"
        const val WAITING = ".wav"
        const val REFUSED = ".refused"
    }
}
