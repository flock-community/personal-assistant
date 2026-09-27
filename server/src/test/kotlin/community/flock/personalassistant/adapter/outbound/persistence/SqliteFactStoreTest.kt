package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.RelationId
import community.flock.personalassistant.domain.model.Subject
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.datatest.withData
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldHaveSize
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.dao.DataAccessException
import org.springframework.jdbc.core.simple.JdbcClient
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant
import java.util.UUID

@SpringBootTest(properties = ["omlx.model=test-model"])
class SqliteFactStoreTest : FunSpec() {
    @Autowired
    private lateinit var store: SqliteFactStore

    @Autowired
    private lateinit var jdbcClient: JdbcClient

    @Autowired
    private lateinit var threads: SqliteThreadStore

    init {
        extensions(SpringExtension())

        beforeTest {
            jdbcClient.sql("DELETE FROM thread_summaries").update()
            jdbcClient.sql("DELETE FROM facts").update()
            jdbcClient.sql("DELETE FROM facts_fts").update()
        }

        test("round-trips a fact without embedding, with its thread and message") {
            val thread = Thread(ThreadId.mint(), "house move ${UUID.randomUUID()}").also(threads::save)
            val saved = fact(embedding = null, threadId = thread.id)

            store.save(saved)

            store.findById(saved.id) shouldBe saved
            threads.find(thread.id) shouldBe thread
        }

        test("a superseded fact keeps its history but leaves the current facts of its thread") {
            val thread = Thread(ThreadId.mint(), "house move ${UUID.randomUUID()}").also(threads::save)
            val old = fact(statement = "The move is in March", threadId = thread.id).also(store::save)
            val new = fact(statement = "The move is in April", threadId = thread.id, validFrom = Instant.parse("2026-02-01T00:00:00Z")).also(store::save)
            val at = Instant.parse("2026-02-01T00:00:00Z")

            store.supersede(old.id, at)
            store.supersede(old.id, Instant.parse("2026-03-01T00:00:00Z"))

            store.findCurrentByThread(thread.id, limit = 10) shouldBe listOf(new)
            store.findById(old.id)?.validTo shouldBe at
            store.findByMessages(listOf(old.messageId, new.messageId)).map { it.id } shouldBe listOf(old.id, new.id)
        }

        test("the current preferences are the preferences not superseded, newest first") {
            val older = fact(statement = "I usually speak Dutch", part = ModelPart.PREFERENCE).also(store::save)
            val newer = fact(statement = "Call me Jules", part = ModelPart.PREFERENCE, validFrom = Instant.parse("2026-03-01T00:00:00Z")).also(store::save)
            val superseded = fact(statement = "Call me Julius", part = ModelPart.PREFERENCE).also(store::save)
            store.save(fact(statement = "I bike to work"))

            store.supersede(superseded.id, Instant.parse("2026-03-01T00:00:00Z"))

            store.findCurrentPreferences() shouldBe listOf(newer, older)
        }

        test("the current Backstory is the Backstory not superseded, erased or inferred, newest first") {
            val older = fact(statement = "I have type 1 diabetes", part = ModelPart.BACKSTORY).also(store::save)
            val newer = fact(statement = "I work at Globex", part = ModelPart.BACKSTORY, validFrom = Instant.parse("2026-03-01T00:00:00Z")).also(store::save)
            val superseded = fact(statement = "I work at Acme", part = ModelPart.BACKSTORY).also(store::save)
            val erased = fact(statement = "I live in Utrecht", part = ModelPart.BACKSTORY).also(store::save)
            store.save(fact(statement = "I seem to prefer mornings", provenance = Provenance.INFERRED, part = ModelPart.BACKSTORY))
            store.save(fact(statement = "Call me Jules", part = ModelPart.PREFERENCE))

            store.supersede(superseded.id, Instant.parse("2026-03-01T00:00:00Z"))
            store.erase(erased.id)

            store.findCurrentBackstory() shouldBe listOf(newer, older)
        }

        test("the current terms of a thread are its terms not superseded, newest first") {
            val thread = Thread(ThreadId.mint(), "work ${UUID.randomUUID()}").also(threads::save)
            val other = Thread(ThreadId.mint(), "choir ${UUID.randomUUID()}").also(threads::save)
            val older = fact(statement = "A PI is a program increment", threadId = thread.id, part = ModelPart.TERM).also(store::save)
            val newer = fact(statement = "The PO is the product owner", threadId = thread.id, part = ModelPart.TERM, validFrom = Instant.parse("2026-03-01T00:00:00Z")).also(store::save)
            val superseded = fact(statement = "A PI is a pull issue", threadId = thread.id, part = ModelPart.TERM).also(store::save)
            store.save(fact(statement = "A tutti is the whole choir", threadId = other.id, part = ModelPart.TERM))
            store.save(fact(statement = "Our PI ends on Friday", threadId = thread.id))

            store.supersede(superseded.id, Instant.parse("2026-03-01T00:00:00Z"))

            store.findCurrentTerms(thread.id) shouldBe listOf(newer, older)
        }

        test("embedding search skips facts without embedding") {
            store.save(fact(embedding = null))

            store.searchByEmbedding(floatArrayOf(1f, 0f, 0f), limit = 3, maxDistance = 2.0).shouldBeEmpty()
        }

        test("save and read a fact back by id including its embedding") {
            val saved = fact()

            store.save(saved)

            store.findById(saved.id) shouldBe saved
        }

        test("round-trips a Relation subject with a closed validity interval") {
            val saved = fact(
                subject = Subject.Relation(RelationId.mint()),
                validTo = Instant.parse("2026-06-01T00:00:00Z"),
            )

            store.save(saved)

            store.findById(saved.id) shouldBe saved
        }

        test("keyword search finds a saved fact") {
            val saved = fact(statement = "The user prefers dark mode")

            store.save(saved)

            store.searchByKeyword("dark", limit = 10) shouldBe listOf(saved)
        }

        test("keyword search finds a fact that shares one word with a message") {
            val saved = fact(statement = "The move is planned for March")
            store.save(fact(statement = "The user prefers tea"))

            store.save(saved)

            store.searchByKeyword("When do we move house again?", limit = 10) shouldBe listOf(saved)
        }

        test("keyword search leaves out a superseded fact") {
            val superseded = fact(statement = "The move is planned for March", validTo = Instant.parse("2026-02-01T00:00:00Z"))
            val current = fact(statement = "The move is planned for May")
            store.save(superseded)
            store.save(current)

            store.searchByKeyword("move", limit = 10) shouldBe listOf(current)
        }

        test("keyword search puts the fact that shares the most words first") {
            val weak = fact(statement = "The user bought a house in Utrecht last year")
            val strong = fact(statement = "The house move to Amsterdam is planned for March")
            store.save(weak)
            store.save(strong)

            store.searchByKeyword("house move Amsterdam", limit = 10) shouldBe listOf(strong, weak)
        }

        test("keyword search keeps every match at a minimum score of zero and none above the best score") {
            val saved = fact(statement = "The move is planned for March")
            store.save(saved)

            store.searchByKeyword("move", limit = 10, minScore = 0.0) shouldBe listOf(saved)
            store.searchByKeyword("move", limit = 10, minScore = 1_000.0) shouldBe emptyList()
        }

        test("keyword search returns at most limit facts") {
            repeat(3) { store.save(fact(statement = "The move is planned, note $it")) }

            store.searchByKeyword("move", limit = 2) shouldHaveSize 2
        }

        context("keyword search handles punctuation and reserved words without throwing") {
            withData(
                "secret-code",
                "x:y",
                "user's",
                "\"quoted",
                "NEAR",
            ) { token ->
                val saved = fact(statement = "A fact mentioning $token in its statement")
                store.save(saved)

                store.searchByKeyword(token, limit = 10) shouldBe listOf(saved)
            }
        }

        test("keyword search matches no fact on a token that is only punctuation") {
            val saved = fact(statement = "The move is planned for March")
            store.save(saved)

            store.searchByKeyword("move - again ?", limit = 10) shouldBe listOf(saved)
        }

        test("keyword search returns nothing for blank input") {
            store.save(fact())

            store.searchByKeyword("", limit = 10).shouldBeEmpty()
            store.searchByKeyword("   ", limit = 10).shouldBeEmpty()
            store.searchByKeyword("? - !", limit = 10).shouldBeEmpty()
        }

        test("keyword search returns nothing for a query of only stopwords, without throwing") {
            store.save(fact(statement = "The move is planned for March"))

            store.searchByKeyword("What did we do?", limit = 10).shouldBeEmpty()
        }

        test("keyword search no longer matches on shared stopwords alone") {
            store.save(fact(statement = "I practise the cello for half an hour most evenings"))
            val saved = fact(statement = "My physio wants me to check my knee exercises")
            store.save(saved)

            store.searchByKeyword("What did the physio say I should be doing?", limit = 10) shouldBe listOf(saved)
        }

        test("correct rewrites the statement and its full-text entry, and keeps the validity interval") {
            val misheard = fact(statement = "I start at Akme", embedding = floatArrayOf(1f, 0f, 0f))
            store.save(misheard)

            store.correct(misheard.id, "I start at Acme", null)

            store.findById(misheard.id) shouldBe misheard.copy(statement = "I start at Acme", embedding = null)
            store.searchByKeyword("Acme", limit = 10).map { it.id } shouldBe listOf(misheard.id)
            ftsIndexContains("akme") shouldBe false
        }

        test("erase removes the fact, its fts entry, and it no longer appears in search") {
            val saved = fact(statement = "The user prefers dark mode")
            store.save(saved)

            store.erase(saved.id)

            store.findById(saved.id).shouldBeNull()
            store.searchByKeyword("dark", limit = 10).shouldBeEmpty()
            ftsRowCount(saved.id) shouldBe 0
        }

        test("erase purges the fts index, leaving no trace of the statement's tokens") {
            val distinctiveToken = "zzzflibbertigibbet"
            val erased = fact(statement = "A fact mentioning $distinctiveToken in its statement")
            store.save(erased)
            repeat(5) { store.save(fact(statement = "A filler fact number $it")) }

            store.erase(erased.id)

            ftsIndexContains(distinctiveToken) shouldBe false
        }

        test("erase leaves no trace of the statement or the embedding in the database file") {
            val distinctiveToken = "zzzquockerwodger"
            val distinctiveEmbedding = floatArrayOf(123.456f, -654.321f, 42.4242f)
            val erased = fact(statement = "A fact mentioning $distinctiveToken in its statement", embedding = distinctiveEmbedding)
            store.save(erased)
            repeat(5) { store.save(fact(statement = "A filler fact number $it")) }

            store.erase(erased.id)

            val file = Files.readAllBytes(Path.of(System.getProperty("personal-assistant.db-path")))
            contains(file, distinctiveToken.toByteArray()) shouldBe false
            contains(file, littleEndian(distinctiveEmbedding)) shouldBe false
        }

        test("erasing one fact leaves another intact") {
            val kept = fact(statement = "The user prefers dark mode")
            val erased = fact(statement = "The user prefers tea")
            store.save(kept)
            store.save(erased)

            store.erase(erased.id)

            store.findById(kept.id) shouldBe kept
            store.findById(erased.id).shouldBeNull()
        }

        test("erasing an unknown id is a no-op") {
            val kept = fact(statement = "The user prefers dark mode")
            store.save(kept)

            store.erase(FactId.mint())

            store.findById(kept.id) shouldBe kept
        }

        test("saving a duplicate id throws and leaves exactly one fts row") {
            val saved = fact(statement = "The user prefers dark mode")
            store.save(saved)

            shouldThrow<DataAccessException> {
                store.save(saved.copy(statement = "A different statement"))
            }

            ftsRowCount(saved.id) shouldBe 1
        }

        test("save refuses an inferred fact about a Relation") {
            val refused = fact(subject = Subject.Relation(RelationId.mint()), provenance = Provenance.INFERRED)

            shouldThrow<DataAccessException> { store.save(refused) }

            store.findById(refused.id).shouldBeNull()
            ftsRowCount(refused.id) shouldBe 0
        }

        test("save accepts an inferred fact about the user and an asserted fact about a Relation") {
            val aboutUser = fact(provenance = Provenance.INFERRED)
            val aboutRelation = fact(subject = Subject.Relation(RelationId.mint()), provenance = Provenance.ASSERTED)

            store.save(aboutUser)
            store.save(aboutRelation)

            store.findById(aboutUser.id) shouldBe aboutUser
            store.findById(aboutRelation.id) shouldBe aboutRelation
        }

        test("searchByEmbedding orders facts by cosine distance to the query vector") {
            val close = fact(statement = "Close fact", embedding = floatArrayOf(1f, 0f, 0f))
            val medium = fact(statement = "Medium fact", embedding = floatArrayOf(0f, 1f, 0f))
            val far = fact(statement = "Far fact", embedding = floatArrayOf(-1f, 0f, 0f))
            store.save(medium)
            store.save(far)
            store.save(close)

            val results = store.searchByEmbedding(floatArrayOf(0.9f, 0.1f, 0f), limit = 3, maxDistance = 2.0)

            results.map { it.id } shouldBe listOf(close.id, medium.id, far.id)
        }

        test("searchByEmbedding leaves out superseded facts and facts beyond the maximum distance") {
            val close = fact(statement = "Close fact", embedding = floatArrayOf(1f, 0f, 0f))
            val superseded = fact(statement = "Superseded fact", embedding = floatArrayOf(1f, 0f, 0f), validTo = Instant.parse("2026-02-01T00:00:00Z"))
            val far = fact(statement = "Far fact", embedding = floatArrayOf(0f, 1f, 0f))
            listOf(close, superseded, far).forEach(store::save)

            val results = store.searchByEmbedding(floatArrayOf(1f, 0f, 0f), limit = 10, maxDistance = 0.5)

            results.map { it.id } shouldBe listOf(close.id)
        }

        test("correct with an embedding stores the embedding of the new statement") {
            val misheard = fact(statement = "I start at Akme", embedding = floatArrayOf(1f, 0f, 0f))
            store.save(misheard)

            store.correct(misheard.id, "I start at Acme", floatArrayOf(0f, 1f, 0f))

            store.findById(misheard.id)!!.embedding shouldBe floatArrayOf(0f, 1f, 0f)
        }

        test("findCurrentWithoutEmbedding returns current facts that have no embedding, and setEmbedding gives them one") {
            val missing = fact(statement = "No vector yet", embedding = null)
            val superseded = fact(statement = "Old, no vector", embedding = null, validTo = Instant.parse("2026-02-01T00:00:00Z"))
            val embedded = fact(statement = "Has a vector")
            listOf(missing, superseded, embedded).forEach(store::save)

            store.findCurrentWithoutEmbedding(limit = 10).map { it.id } shouldBe listOf(missing.id)

            store.setEmbedding(missing.id, floatArrayOf(0.5f, 0.5f, 0f))

            store.findById(missing.id)!!.embedding shouldBe floatArrayOf(0.5f, 0.5f, 0f)
            store.findCurrentWithoutEmbedding(limit = 10).shouldBeEmpty()
        }
    }

    private fun fact(
        statement: String = "The user prefers dark mode",
        subject: Subject = Subject.User,
        provenance: Provenance = Provenance.ASSERTED,
        validTo: Instant? = null,
        embedding: FloatArray? = floatArrayOf(0.1f, -0.2f, 0.3f),
        threadId: ThreadId? = null,
        validFrom: Instant = Instant.parse("2026-01-01T00:00:00Z"),
        messageId: MessageId = MessageId.mint(),
        part: ModelPart? = null,
    ) = Fact(
        id = FactId.mint(),
        statement = statement,
        subject = subject,
        provenance = provenance,
        validFrom = validFrom,
        validTo = validTo,
        threadId = threadId,
        messageId = messageId,
        embedding = embedding,
        part = part,
    )

    private fun ftsRowCount(id: FactId): Int =
        jdbcClient.sql("SELECT COUNT(*) FROM facts_fts WHERE id = :id")
            .param("id", id.value.toString())
            .query { rs, _ -> rs.getInt(1) }
            .single()

    private fun ftsIndexContains(token: String): Boolean {
        val needle = token.toByteArray()
        val blocks = jdbcClient.sql("SELECT block FROM facts_fts_data")
            .query { rs, _ -> rs.getBytes("block") }
            .list()
        return blocks.filterNotNull().any { contains(it, needle) }
    }

    private fun littleEndian(values: FloatArray): ByteArray {
        val buffer = ByteBuffer.allocate(values.size * Float.SIZE_BYTES).order(ByteOrder.LITTLE_ENDIAN)
        values.forEach(buffer::putFloat)
        return buffer.array()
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
