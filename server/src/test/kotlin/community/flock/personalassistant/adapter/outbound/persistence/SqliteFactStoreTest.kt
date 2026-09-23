package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import java.nio.file.Path
import java.sql.DriverManager
import java.sql.SQLException
import java.time.Instant
import java.util.UUID
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import org.junit.jupiter.api.io.TempDir

class SqliteFactStoreTest {

    @TempDir
    lateinit var tempDir: Path

    private fun newStore(): SqliteFactStore = SqliteFactStore(tempDir.resolve("facts.sqlite").toString())

    private fun fact(
        statement: String = "The user prefers dark mode",
        subject: Subject = Subject.User,
        validTo: Instant? = null,
    ) = Fact(
        id = UUID.randomUUID(),
        statement = statement,
        subject = subject,
        provenance = Provenance.ASSERTED,
        validFrom = Instant.parse("2026-01-01T00:00:00Z"),
        validTo = validTo,
        embedding = floatArrayOf(0.1f, -0.2f, 0.3f),
    )

    @Test
    fun `save and read a fact back by id including its embedding`() {
        newStore().use { store ->
            val saved = fact()

            store.save(saved)

            assertEquals(saved, store.findById(saved.id))
        }
    }

    @Test
    fun `round-trips a Relation subject with a closed validity interval`() {
        newStore().use { store ->
            val saved = fact(
                subject = Subject.Relation(UUID.randomUUID()),
                validTo = Instant.parse("2026-06-01T00:00:00Z"),
            )

            store.save(saved)

            assertEquals(saved, store.findById(saved.id))
        }
    }

    @Test
    fun `keyword search finds a saved fact`() {
        newStore().use { store ->
            val saved = fact(statement = "The user prefers dark mode")

            store.save(saved)

            assertEquals(listOf(saved), store.searchByKeyword("dark"))
        }
    }

    @Test
    fun `keyword search handles punctuation, reserved words and blank input without throwing`() {
        newStore().use { store ->
            val trickyTokens = listOf(
                "secret-code",
                "x:y",
                "user's",
                "\"quoted",
                "AND",
                "NOT",
            )
            val saved = trickyTokens.map { token ->
                fact(statement = "A fact mentioning $token in its statement").also(store::save)
            }

            trickyTokens.forEachIndexed { index, token ->
                assertEquals(listOf(saved[index]), store.searchByKeyword(token))
            }
            assertTrue(store.searchByKeyword("").isEmpty())
            assertTrue(store.searchByKeyword("   ").isEmpty())
        }
    }

    @Test
    fun `erase removes the fact, its fts entry, and it no longer appears in search`() {
        newStore().use { store ->
            val saved = fact(statement = "The user prefers dark mode")
            store.save(saved)

            store.erase(saved.id)

            assertNull(store.findById(saved.id))
            assertTrue(store.searchByKeyword("dark").isEmpty())
            assertFalse(ftsRowExists(saved.id))
        }
    }

    @Test
    fun `erase purges the fts index, leaving no trace of the statement's tokens`() {
        newStore().use { store ->
            val distinctiveToken = "zzzflibbertigibbet"
            val erased = fact(statement = "A fact mentioning $distinctiveToken in its statement")
            store.save(erased)
            repeat(5) { store.save(fact(statement = "A filler fact number $it")) }

            store.erase(erased.id)

            assertFalse(ftsIndexContains(distinctiveToken))
        }
    }

    @Test
    fun `erasing one fact leaves another intact`() {
        newStore().use { store ->
            val kept = fact(statement = "The user prefers dark mode")
            val erased = fact(statement = "The user prefers tea")
            store.save(kept)
            store.save(erased)

            store.erase(erased.id)

            assertEquals(kept, store.findById(kept.id))
            assertNull(store.findById(erased.id))
        }
    }

    @Test
    fun `erasing an unknown id is a no-op`() {
        newStore().use { store ->
            val kept = fact(statement = "The user prefers dark mode")
            store.save(kept)

            store.erase(UUID.randomUUID())

            assertEquals(kept, store.findById(kept.id))
        }
    }

    @Test
    fun `saving a duplicate id throws and leaves exactly one fts row`() {
        newStore().use { store ->
            val saved = fact(statement = "The user prefers dark mode")
            store.save(saved)

            assertFailsWith<SQLException> {
                store.save(saved.copy(statement = "A different statement"))
            }

            assertEquals(1, ftsRowCount(saved.id))
        }
    }

    private fun ftsRowExists(id: UUID): Boolean = ftsRowCount(id) == 1

    private fun ftsRowCount(id: UUID): Int =
        DriverManager.getConnection("jdbc:sqlite:${tempDir.resolve("facts.sqlite")}").use { connection ->
            connection.prepareStatement("SELECT COUNT(*) FROM facts_fts WHERE id = ?").use { statement ->
                statement.setString(1, id.toString())
                statement.executeQuery().use { rows -> rows.next(); rows.getInt(1) }
            }
        }

    private fun ftsIndexContains(token: String): Boolean {
        val needle = token.toByteArray()
        DriverManager.getConnection("jdbc:sqlite:${tempDir.resolve("facts.sqlite")}").use { connection ->
            connection.prepareStatement("SELECT block FROM facts_fts_data").use { statement ->
                statement.executeQuery().use { rows ->
                    while (rows.next()) {
                        val block = rows.getBytes("block") ?: continue
                        if (contains(block, needle)) return true
                    }
                }
            }
        }
        return false
    }

    private fun contains(haystack: ByteArray, needle: ByteArray): Boolean {
        if (needle.isEmpty() || needle.size > haystack.size) return false
        outer@ for (start in 0..haystack.size - needle.size) {
            for (i in needle.indices) {
                if (haystack[start + i] != needle[i]) continue@outer
            }
            return true
        }
        return false
    }
}
