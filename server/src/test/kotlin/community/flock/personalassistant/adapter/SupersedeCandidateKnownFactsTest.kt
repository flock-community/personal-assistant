package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.datatest.withData
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import org.springframework.boot.builder.SpringApplicationBuilder
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.nio.file.Files
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Gap 4 (PER-75): Extraction can only supersede a known Fact, and ReplyService.extractOnce builds knownFacts as
 * recalled + shown (part 2) + currentFactsOf(verbatimTurns + input). An older Fact seeded outside this Session holds
 * no Preference, Backstory or Term, so it is never shown, and its messageId matches no Message in part 5 or the
 * input, so it is never a current Fact of one either. It reaches knownFacts only through Recall. With no embedding
 * endpoint configured here, Recall's vector arm never runs (ReplyService.embedQuery catches the failure and returns
 * null), so these cases measure the keyword arm alone: whether the batch shares a non-stopword token with the older
 * Fact's statement (FtsMatchQuery, ADR 0015 amendment).
 */
class SupersedeCandidateKnownFactsTest : FunSpec() {
    private val json = JsonMapper.builder().build()
    private val requests = CopyOnWriteArrayList<JsonNode>()

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/chat/completions") { exchange ->
                val request = json.readTree(exchange.requestBody).also(requests::add)
                val content = if (request.has("response_format")) NO_FACTS else "stub reply"
                val body = json.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to content)))))
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }

    init {
        afterSpec { model.stop(0) }
        beforeTest { requests.clear() }

        context("whether the older Fact reaches knownFacts") {
            withData(nameFn = { it.name }, cases()) { case ->
                val knownFacts = extractionKnownFacts(case)
                if (case.reachesKnownFacts) knownFacts shouldContain case.olderFact else knownFacts shouldNotContain case.olderFact
            }
        }
    }

    private data class Case(
        val name: String,
        val olderFact: String,
        val earlierTurns: List<String>,
        val contradictingBatch: String,
        val reachesKnownFacts: Boolean,
    )

    private fun cases() =
        listOf(
            Case(
                name = "no shared word: moved house",
                olderFact = "I live in Utrecht.",
                earlierTurns = listOf("What's a good recipe for pea soup?", "Any tips for a rainy weekend?"),
                contradictingBatch = "We moved to Leiden last month.",
                reachesKnownFacts = false,
            ),
            Case(
                name = "shared word \"budget\": grocery budget raised",
                olderFact = "My weekly grocery budget is about 120 euros.",
                earlierTurns = listOf("What's the capital of Peru?", "Recommend a good thriller novel."),
                contradictingBatch = "I've raised the grocery budget to 150 a week.",
                reachesKnownFacts = true,
            ),
            Case(
                name = "Dutch, no shared word: verhuisd naar Leiden",
                olderFact = "Ik woon in Utrecht.",
                earlierTurns = listOf("Wat is een goed recept voor erwtensoep?", "Heb je tips voor een regenachtig weekend?"),
                contradictingBatch = "We zijn vorige maand naar Leiden verhuisd.",
                reachesKnownFacts = false,
            ),
            Case(
                name = "Dutch, shared word \"boodschappenbudget\"",
                olderFact = "Mijn wekelijkse boodschappenbudget is ongeveer 120 euro.",
                earlierTurns = listOf("Wat is de hoofdstad van Peru?", "Raad een goede thriller aan."),
                contradictingBatch = "Ik heb het boodschappenbudget verhoogd naar 150 per week.",
                reachesKnownFacts = true,
            ),
            Case(
                name = "shared word \"manager\": manager changed",
                olderFact = "My manager is Pieter Janssen.",
                earlierTurns = listOf("What's a good podcast about history?", "Any board game suggestions?"),
                contradictingBatch = "My manager now is Fatima Yilmaz.",
                reachesKnownFacts = true,
            ),
        )

    /** The "Known facts:" section of the Extraction instruction, after seeding [Case.olderFact] outside the Session and running its turns. */
    private fun extractionKnownFacts(case: Case): String {
        val db = Files.createTempDirectory("supersede-known-facts").resolve("personal-assistant.sqlite")
        SpringApplicationBuilder(Application::class.java).run(
            "--server.port=0",
            "--personal-assistant.db-path=$db",
            "--omlx.base-url=http://127.0.0.1:${model.address.port}",
            "--omlx.model=test-model",
        ).use { app ->
            app.getBean(FactStore::class.java).save(
                Fact(FactId.mint(), case.olderFact, Subject.User, Provenance.ASSERTED, Instant.parse("2026-01-01T08:00:00Z"), null, null, MessageId.mint(), null),
            )
            val sessions = app.getBean(SessionRepository::class.java)
            val sessionId = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-20T08:00:00Z"), null, emptyList()))
            case.earlierTurns.forEachIndexed { index, text ->
                sessions.append(sessionId, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:0$index:00Z"), text)))
            }
            val batch = sessions.append(sessionId, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:10:00Z"), case.contradictingBatch)))

            app.getBean(ReplyService::class.java).replyNow(sessionId, batch)

            return requests.single { it.has("response_format") }["messages"].values().last()["content"].asString().substringAfter("Known facts:")
        }
    }

    companion object {
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""
    }
}
