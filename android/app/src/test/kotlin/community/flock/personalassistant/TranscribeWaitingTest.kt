package community.flock.personalassistant

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.time.Instant
import java.util.UUID

/** Transcription on the phone (ADR 0035): the transcript takes the audio's place, and what fails stays on the phone. */
class TranscribeWaitingTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val queue by lazy { VoiceNoteQueue(folder.root) }

    private fun save(minute: Int): VoiceNote {
        val part = queue.begin(Instant.parse("2026-11-11T09:00:00Z").plusSeconds(60L * minute), UUID.randomUUID())
        WavWriter(part).use { it.write(ByteArray(4), 4) }
        return queue.commit(part)!!
    }

    @Test
    fun `a transcript takes the place of its audio, under the same capture id and time`() {
        val note = save(1)

        transcribeWaiting(queue, { Transcribed.Text("  Koop melk.  ") })

        val waiting = queue.waiting().single()
        assertEquals(note.id, waiting.id)
        assertEquals(note.authoredAt, waiting.authoredAt)
        assertTrue(waiting.isTranscript)
        assertEquals("Koop melk.", waiting.file.readText())
        assertFalse(note.file.exists())
        assertTrue(queue.audio().isEmpty())
    }

    @Test
    fun `a voice note the phone cannot transcribe is set aside, and trying again makes it wait again`() {
        val failed = save(1)
        val heardNothing = save(2)

        transcribeWaiting(queue, { if (it.id == failed.id) Transcribed.Failed else Transcribed.Text(" ") })

        assertTrue(queue.waiting().isEmpty())
        assertEquals(listOf(failed.id, heardNothing.id), queue.untranscribed().map { it.id })

        queue.retryUntranscribed()
        assertEquals(listOf(failed.id, heardNothing.id), queue.audio().map { it.id })

        queue.deleteUntranscribed()
        transcribeWaiting(queue, { Transcribed.Failed })
        queue.deleteUntranscribed()
        assertTrue(folder.root.listFiles()!!.isEmpty())
    }

    @Test
    fun `when the phone cannot transcribe now, the audio waits and the rest with it`() {
        save(1)
        save(2)
        var asked = 0

        transcribeWaiting(queue, {
            asked++
            Transcribed.Later
        })

        assertEquals(1, asked)
        assertEquals(2, queue.audio().size)
        assertTrue(queue.untranscribed().isEmpty())
    }

    @Test
    fun `with transcription on the phone only transcripts are sent, and a refused one stays a transcript`() {
        val spoken = save(1)
        val audio = save(2)
        transcribeWaiting(queue, { if (it.id == spoken.id) Transcribed.Text("Bel Anouk.") else Transcribed.Later })
        val sent = mutableListOf<UUID>()

        sendWaiting(queue, { note ->
            sent += note.id
            Sent.REFUSED
        }, sends = { it.isTranscript })

        assertEquals(listOf(spoken.id), sent)
        assertEquals(listOf(audio.id), queue.waiting().map { it.id })
        assertTrue(queue.refused().single().isTranscript)

        queue.retryRefused()
        val back = queue.waiting().first { it.id == spoken.id }
        assertTrue(back.isTranscript)
        assertEquals("Bel Anouk.", back.file.readText())
    }
}
