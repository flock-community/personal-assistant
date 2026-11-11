package community.flock.personalassistant

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.time.Instant
import java.util.UUID

class SendWaitingTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val queue by lazy { VoiceNoteQueue(folder.root) }

    private fun save(minute: Int): VoiceNote {
        val part = queue.begin(Instant.parse("2026-11-11T09:00:00Z").plusSeconds(60L * minute), UUID.randomUUID())
        WavWriter(part).use { it.write(ByteArray(4), 4) }
        return queue.commit(part)!!
    }

    @Test
    fun `a voice note the backend cannot take now does not hold back the ones after it`() {
        val stuck = save(1)
        val next = save(2)
        val sent = mutableListOf<UUID>()

        val done = sendWaiting(queue, { note ->
            sent += note.id
            if (note.id == stuck.id) Sent.LATER else Sent.ACKNOWLEDGED
        })

        assertFalse(done)
        assertEquals(listOf(stuck.id, next.id), sent)
        assertEquals(listOf(stuck.id), queue.waiting().map { it.id })
    }

    @Test
    fun `when the backend does not answer the rest waits without being sent`() {
        save(1)
        save(2)
        var sends = 0

        val done = sendWaiting(queue, { sends++; Sent.UNREACHABLE })

        assertFalse(done)
        assertEquals(1, sends)
        assertEquals(2, queue.waiting().size)
    }

    @Test
    fun `a voice note saved while the queue is sent goes in the same drain`() {
        val first = save(1)
        var second: VoiceNote? = null

        val done = sendWaiting(queue, { note ->
            if (note.id == first.id) second = save(2)
            Sent.ACKNOWLEDGED
        })

        assertTrue(done)
        assertTrue(queue.waiting().isEmpty())
        assertFalse(second!!.file.exists())
    }

    @Test
    fun `a refused voice note is set aside and the drain is done`() {
        save(1)

        assertTrue(sendWaiting(queue, { Sent.REFUSED }))
        assertEquals(1, queue.refused().size)
    }
}
