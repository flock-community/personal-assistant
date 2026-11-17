package community.flock.personalassistant

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.time.Instant
import java.util.UUID

class VoiceNoteQueueTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val queue by lazy { VoiceNoteQueue(folder.root) }
    private val nine = Instant.parse("2026-11-11T09:00:00Z")

    private fun record(at: Instant, samples: Int = 4, id: UUID = UUID.randomUUID()): File {
        val part = queue.begin(at, id)
        WavWriter(part).use { it.write(ByteArray(samples), samples) }
        return part
    }

    private fun sizes(file: File): Pair<Int, Int> {
        val header = ByteBuffer.wrap(file.readBytes()).order(ByteOrder.LITTLE_ENDIAN)
        return header.getInt(4) to header.getInt(40)
    }

    @Test
    fun `a finished recording waits with its capture id and capture time`() {
        val id = UUID.randomUUID()

        val note = queue.commit(record(nine, samples = 320, id = id))!!

        assertEquals(listOf(note), queue.waiting())
        assertEquals(id, note.id)
        assertEquals(nine, note.authoredAt)
        assertEquals(Wav.HEADER_BYTES + 320L, note.file.length())
        assertEquals(356 to 320, sizes(note.file))
        assertArrayEquals("RIFF".toByteArray(), note.file.readBytes().copyOf(4))
    }

    @Test
    fun `voice notes wait oldest first`() {
        val later = queue.commit(record(nine.plusSeconds(60)))!!
        val earlier = queue.commit(record(nine))!!

        assertEquals(listOf(earlier, later), queue.waiting())
    }

    @Test
    fun `a recording without a sample is dropped`() {
        assertNull(queue.commit(record(nine, samples = 0)))

        assertTrue(queue.waiting().isEmpty())
        assertTrue(folder.root.list()!!.isEmpty())
    }

    @Test
    fun `a recording that was cut off waits with a header for the samples it has`() {
        val part = queue.begin(nine)
        part.writeBytes(Wav.header(0) + ByteArray(321))
        assertTrue(queue.waiting().isEmpty())

        queue.recover()

        val note = queue.waiting().single()
        assertEquals(nine, note.authoredAt)
        assertEquals(356 to 320, sizes(note.file))
    }

    @Test
    fun `a recording that was cut off before the first sample is dropped`() {
        queue.begin(nine).writeBytes(Wav.header(0))

        queue.recover()

        assertTrue(folder.root.list()!!.isEmpty())
    }

    @Test
    fun `a refused voice note is kept apart until the user sends it again or deletes it`() {
        val note = queue.commit(record(nine))!!

        queue.refuse(note)
        assertTrue(queue.waiting().isEmpty())
        assertEquals(listOf(note.id), queue.refused().map { it.id })

        queue.retryRefused()
        assertEquals(listOf(note), queue.waiting())

        queue.refuse(note)
        queue.deleteRefused()
        assertTrue(folder.root.list()!!.isEmpty())
    }

    @Test
    fun `an acknowledged voice note is gone from the phone`() {
        val note = queue.commit(record(nine))!!

        queue.delete(note)

        assertTrue(folder.root.list()!!.isEmpty())
    }

    @Test
    fun `the counts are those of the lists, whatever state each voice note is in`() {
        assertEquals(VoiceNoteQueue.Counts(waiting = 0, refused = 0, untranscribed = 0), queue.counts())

        val sent = queue.commit(record(nine))!!
        val transcribed = queue.commit(record(nine.plusSeconds(1)))!!
        val refusedAudio = queue.commit(record(nine.plusSeconds(2)))!!
        val refusedText = queue.commit(record(nine.plusSeconds(3)))!!
        val setAside = queue.commit(record(nine.plusSeconds(4)))!!
        record(nine.plusSeconds(5)) // still recording: not counted
        queue.transcribed(transcribed, "call the plumber")
        queue.refuse(refusedAudio)
        queue.refuse(queue.transcribed(refusedText, "buy milk")!!)
        queue.setAside(setAside)
        // A crash between writing a transcript and deleting its audio leaves both: one voice note, not two.
        val both = queue.commit(record(nine.plusSeconds(6)))!!
        queue.transcribed(both, "water the plants")
        both.file.writeBytes(ByteArray(Wav.HEADER_BYTES + 4))

        val counts = queue.counts()
        assertEquals(queue.waiting().size, counts.waiting)
        assertEquals(queue.refused().size, counts.refused)
        assertEquals(queue.untranscribed().size, counts.untranscribed)
        assertEquals(VoiceNoteQueue.Counts(waiting = 3, refused = 2, untranscribed = 1), counts)
        assertTrue(sent in queue.waiting())
    }
}
