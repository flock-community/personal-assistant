package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.IsolationMode
import io.kotest.core.spec.style.FunSpec
import io.kotest.datatest.withData
import io.kotest.engine.spec.tempdir
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import java.io.File
import java.sql.DriverManager
import java.sql.SQLException
import java.time.Instant
import java.util.UUID

private val vecExtensionPath: String by lazy {
    val path = System.getProperty("sqliteVec.path").orEmpty()
    check(path.isNotBlank() && File(path).exists()) {
        "sqlite-vec extension not found at '$path' -- run 'make vec' from the repo root first."
    }
    path
}

class SqliteFactStoreTest : FunSpec({

    isolationMode = IsolationMode.InstancePerTest

    val tempDir = tempdir()
    val dbPath = File(tempDir, "facts.sqlite").absolutePath

    fun newStore(): SqliteFactStore = SqliteFactStore(dbPath, vecExtensionPath)

    fun fact(
        statement: String = "The user prefers dark mode",
        subject: Subject = Subject.User,
        validTo: Instant? = null,
        embedding: FloatArray = floatArrayOf(0.1f, -0.2f, 0.3f),
    ) = Fact(
        id = UUID.randomUUID(),
        statement = statement,
        subject = subject,
        provenance = Provenance.ASSERTED,
        validFrom = Instant.parse("2026-01-01T00:00:00Z"),
        validTo = validTo,
        embedding = embedding,
    )

    fun ftsRowCount(id: UUID): Int =
        DriverManager.getConnection("jdbc:sqlite:$dbPath").use { connection ->
            connection.prepareStatement("SELECT COUNT(*) FROM facts_fts WHERE id = ?").use { statement ->
                statement.setString(1, id.toString())
                statement.executeQuery().use { rows -> rows.next(); rows.getInt(1) }
            }
        }

    fun ftsIndexContains(token: String): Boolean {
        val needle = token.toByteArray()
        fun contains(haystack: ByteArray): Boolean {
            if (needle.size > haystack.size) return false
            outer@ for (start in 0..haystack.size - needle.size) {
                for (i in needle.indices) {
                    if (haystack[start + i] != needle[i]) continue@outer
                }
                return true
            }
            return false
        }
        DriverManager.getConnection("jdbc:sqlite:$dbPath").use { connection ->
            connection.prepareStatement("SELECT block FROM facts_fts_data").use { statement ->
                statement.executeQuery().use { rows ->
                    while (rows.next()) {
                        val block = rows.getBytes("block") ?: continue
                        if (contains(block)) return true
                    }
                }
            }
        }
        return false
    }

    test("save and read a fact back by id including its embedding") {
        newStore().use { store ->
            val saved = fact()

            store.save(saved)

            store.findById(saved.id) shouldBe saved
        }
    }

    test("round-trips a Relation subject with a closed validity interval") {
        newStore().use { store ->
            val saved = fact(
                subject = Subject.Relation(UUID.randomUUID()),
                validTo = Instant.parse("2026-06-01T00:00:00Z"),
            )

            store.save(saved)

            store.findById(saved.id) shouldBe saved
        }
    }

    test("keyword search finds a saved fact") {
        newStore().use { store ->
            val saved = fact(statement = "The user prefers dark mode")

            store.save(saved)

            store.searchByKeyword("dark") shouldBe listOf(saved)
        }
    }

    context("keyword search handles punctuation and reserved words without throwing") {
        withData(
            "secret-code",
            "x:y",
            "user's",
            "\"quoted",
            "AND",
            "NOT",
        ) { token ->
            newStore().use { store ->
                val saved = fact(statement = "A fact mentioning $token in its statement")
                store.save(saved)

                store.searchByKeyword(token) shouldBe listOf(saved)
            }
        }
    }

    test("keyword search returns nothing for blank input") {
        newStore().use { store ->
            store.save(fact())

            store.searchByKeyword("").shouldBeEmpty()
            store.searchByKeyword("   ").shouldBeEmpty()
        }
    }

    test("erase removes the fact, its fts entry, and it no longer appears in search") {
        newStore().use { store ->
            val saved = fact(statement = "The user prefers dark mode")
            store.save(saved)

            store.erase(saved.id)

            store.findById(saved.id).shouldBeNull()
            store.searchByKeyword("dark").shouldBeEmpty()
            ftsRowCount(saved.id) shouldBe 0
        }
    }

    test("erase purges the fts index, leaving no trace of the statement's tokens") {
        newStore().use { store ->
            val distinctiveToken = "zzzflibbertigibbet"
            val erased = fact(statement = "A fact mentioning $distinctiveToken in its statement")
            store.save(erased)
            repeat(5) { store.save(fact(statement = "A filler fact number $it")) }

            store.erase(erased.id)

            ftsIndexContains(distinctiveToken) shouldBe false
        }
    }

    test("erasing one fact leaves another intact") {
        newStore().use { store ->
            val kept = fact(statement = "The user prefers dark mode")
            val erased = fact(statement = "The user prefers tea")
            store.save(kept)
            store.save(erased)

            store.erase(erased.id)

            store.findById(kept.id) shouldBe kept
            store.findById(erased.id).shouldBeNull()
        }
    }

    test("erasing an unknown id is a no-op") {
        newStore().use { store ->
            val kept = fact(statement = "The user prefers dark mode")
            store.save(kept)

            store.erase(UUID.randomUUID())

            store.findById(kept.id) shouldBe kept
        }
    }

    test("saving a duplicate id throws and leaves exactly one fts row") {
        newStore().use { store ->
            val saved = fact(statement = "The user prefers dark mode")
            store.save(saved)

            shouldThrow<SQLException> {
                store.save(saved.copy(statement = "A different statement"))
            }

            ftsRowCount(saved.id) shouldBe 1
        }
    }

    test("nearest orders facts by cosine distance to the query vector") {
        newStore().use { store ->
            val close = fact(statement = "Close fact", embedding = floatArrayOf(1f, 0f, 0f))
            val medium = fact(statement = "Medium fact", embedding = floatArrayOf(0f, 1f, 0f))
            val far = fact(statement = "Far fact", embedding = floatArrayOf(-1f, 0f, 0f))
            store.save(medium)
            store.save(far)
            store.save(close)

            val results = store.nearest(floatArrayOf(0.9f, 0.1f, 0f), limit = 3)

            results.map { it.id } shouldBe listOf(close.id, medium.id, far.id)
        }
    }
})
