package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldContainExactlyInAnyOrder
import io.kotest.matchers.collections.shouldNotContain
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.dao.DataAccessException
import java.time.Instant
import java.util.UUID

@SpringBootTest(properties = ["omlx.model=test-model"])
class SqliteThreadSummaryStoreTest : FunSpec() {
    @Autowired
    private lateinit var store: SqliteThreadSummaryStore

    @Autowired
    private lateinit var facts: SqliteFactStore

    @Autowired
    private lateinit var threads: SqliteThreadStore

    init {
        extensions(SpringExtension())

        test("round-trips a summary with the Facts it was made from, and a new summary replaces it") {
            val thread = thread()
            val (a, b) = fact(thread) to fact(thread)

            store.save(ThreadSummary(thread.id, "first", listOf(a.id, b.id)))
            store.find(thread.id)!!.madeFrom shouldContainExactlyInAnyOrder listOf(a.id, b.id)

            store.save(ThreadSummary(thread.id, "second", listOf(b.id)))
            store.find(thread.id) shouldBe ThreadSummary(thread.id, "second", listOf(b.id))
        }

        test("erasing what was made from a Fact destroys only the summaries made from it") {
            val (withFact, without) = thread() to thread()
            val erased = fact(withFact)
            val kept = fact(without)
            store.save(ThreadSummary(withFact.id, "made from it", listOf(erased.id)))
            store.save(ThreadSummary(without.id, "not made from it", listOf(kept.id)))

            store.eraseMadeFrom(erased.id) shouldContainExactly listOf(withFact.id)

            store.find(withFact.id).shouldBeNull()
            store.find(without.id)!!.text shouldBe "not made from it"
        }

        test("a Fact cannot be erased while a summary made from it exists") {
            val thread = thread()
            val fact = fact(thread)
            store.save(ThreadSummary(thread.id, "made from it", listOf(fact.id)))

            shouldThrow<DataAccessException> { facts.erase(fact.id) }

            store.eraseMadeFrom(fact.id)
            facts.erase(fact.id)
            facts.findById(fact.id).shouldBeNull()
        }

        test("a Thread stays pending until it is consolidated") {
            val thread = thread()

            store.markPending(listOf(thread.id, thread.id))
            store.markPending(listOf(thread.id))
            store.pending().filter { it == thread.id } shouldContainExactly listOf(thread.id)

            store.consolidated(thread.id)
            store.pending() shouldNotContain thread.id
        }
    }

    private fun thread() = Thread(ThreadId.mint(), "thread ${UUID.randomUUID()}").also(threads::save)

    private fun fact(thread: Thread) =
        Fact(FactId.mint(), "statement ${UUID.randomUUID()}", Subject.User, Provenance.ASSERTED, Instant.parse("2026-09-01T08:00:00Z"), null, thread.id, MessageId.mint(), null)
            .also(facts::save)
}
