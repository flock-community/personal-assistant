package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.adapter.outbound.inference.OmlxModelGateway
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.SessionStateStore
import community.flock.personalassistant.application.service.EraseService
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompts
import community.flock.personalassistant.domain.context.SystemFraming
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.SessionId
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.collections.shouldContain
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldNotContain
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.nulls.shouldNotBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldStartWith
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.context.ApplicationContext
import org.springframework.test.context.DynamicPropertyRegistry
import org.springframework.test.context.DynamicPropertySource
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Instant
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import kotlin.time.Duration.Companion.seconds

@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT)
class SessionApiTest : FunSpec() {
    @Value("\${local.server.port}")
    private var port: Int = 0

    @Autowired
    private lateinit var context: ApplicationContext

    @Autowired
    private lateinit var facts: FactStore

    @Autowired
    private lateinit var sessionStates: SessionStateStore

    @Autowired
    private lateinit var sessions: SessionRepository

    private val http = HttpClient.newHttpClient()
    private val json = JsonMapper.builder().build()

    init {
        extensions(SpringExtension())
        afterSpec { omlx.stop(0) }

        test("without inference.engine there is exactly one gateway, the oMLX one") {
            context.getBeansOfType(ModelGateway::class.java).values.map { it::class } shouldContainExactly
                listOf(OmlxModelGateway::class)
        }

        test("a batch without session opens one and is answered by the model") {
            val first = UUID.randomUUID().toString()
            val second = UUID.randomUUID().toString()

            val receipt = post(sendMessages(null, null, message(first, "2026-09-23T06:00:00Z", "one"), message(second, "2026-09-23T06:01:00Z", "two")))

            receipt.statusCode() shouldBe 200
            val body = json.readTree(receipt.body())
            body["accepted"].strings() shouldContainExactly listOf(first, second)

            val session = awaitMessages(body["sessionId"].asString(), 3)
            session["openedAt"].asString() shouldBe "2026-09-23T06:00:00Z"
            session["messages"].values().map { it["text"].asString() } shouldContainExactly listOf("one", "two", STUB_REPLY)
            session["messages"].values().map { it["role"].asString() } shouldContainExactly listOf("USER", "USER", "ASSISTANT")
            session["messages"][2]["answers"].strings() shouldContainExactly listOf(first, second)
            val replyRequest = replyRequests().last()
            replyRequest["messages"].values().drop(1).map { it["role"].asString() to it["content"].asString().afterTime() } shouldContainExactly
                listOf("user" to "one", "user" to "two")
            replyRequest["messages"][1]["content"].asString() shouldStartWith "Current time: 20"
            replyRequest["messages"][0]["role"].asString() shouldBe "system"
            replyRequest["messages"][0]["content"].asString() shouldStartWith "You are Milo, a personal assistant"
            replyRequest["messages"][0]["content"].asString() shouldContain "The user is in Mykonos."
            replyRequest["messages"][0]["content"].asString() shouldNotContain "Current time"
            replyRequest["model"].asString() shouldBe "test-model"
            replyRequest["chat_template_kwargs"]["enable_thinking"].asBoolean() shouldBe false
        }

        test("a later batch is answered with the earlier turns of the session") {
            val sessionId = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "first"))).body())["sessionId"].asString()
            awaitMessages(sessionId, 2)

            post(sendMessages("\"$sessionId\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:05:00Z", "second")))
            awaitMessages(sessionId, 4)

            replyRequests().last()["messages"].values().drop(1).map { it["role"].asString() to it["content"].asString().afterTime() } shouldContainExactly
                listOf("user" to "first", "assistant" to STUB_REPLY, "user" to "second")
        }

        test("a Message sent with braindump on reaches the model with the braindump line and reads back with the flag") {
            val id = UUID.randomUUID().toString()
            val sessionId = json.readTree(post(sendMessages(null, null, message(id, "2026-09-23T06:00:00Z", "groceries, call mum", braindump = true))).body())["sessionId"].asString()

            val session = awaitMessages(sessionId, 2)
            session["messages"][0]["braindump"].asBoolean() shouldBe true
            replyRequests().last()["messages"][1]["content"].asString().afterTime() shouldBe "${SystemFraming.BRAINDUMP_LINE}\n\ngroceries, call mum"
        }

        test("a session the user opens as Onboarding starts with the opening Message and the Onboarding instructions") {
            val opened = openSession(onboarding = true)

            opened.statusCode() shouldBe 200
            val session = json.readTree(opened.body())
            val opening = session["messages"].values().single()
            opening["role"].asString() shouldBe "ASSISTANT"
            opening["text"].asString() shouldStartWith "Hi, I'm Milo."
            opening["text"].asString() shouldContain "https://github.com/flock-community/personal-assistant/issues"
            opening["answers"].size() shouldBe 0

            val sessionId = session["sessionId"].asString()
            val id = UUID.randomUUID().toString()
            post(sendMessages("\"$sessionId\"", null, message(id, "2026-09-23T06:00:00Z", "I'm Julius"))).statusCode() shouldBe 200

            val answered = awaitMessages(sessionId, 3)
            answered["messages"].values().map { it["role"].asString() } shouldContainExactly listOf("ASSISTANT", "USER", "ASSISTANT")
            val prompt = replyRequests().last()["messages"].values().map { it["role"].asString() to it["content"].asString() }
            prompt.map { it.first } shouldContainExactly listOf("system", "assistant", "user")
            prompt[0].second shouldContain "This is the user's first session"
            prompt[1].second shouldStartWith "Hi, I'm Milo."
            prompt[2].second.afterTime() shouldBe "I'm Julius"
        }

        test("an Onboarding reply carries the Statements extracted from the Session's Messages, for the Read-back") {
            val sessionId = json.readTree(openSession(onboarding = true).body())["sessionId"].asString()
            extractions["Call me Julius, I speak Dutch"] = extraction("", listOf("Julius is his name.", "Julius speaks Dutch."))
            post(sendMessages("\"$sessionId\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "Call me Julius, I speak Dutch")))
            eventually(5.seconds) { sessionStates.find(SessionId(sessionId)).shouldNotBeNull() }

            post(sendMessages("\"$sessionId\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:01:00Z", "Push back hard")))

            awaitMessages(sessionId, 5)
            replyRequests().single { it.lastContent().endsWith("Push back hard") }.lastContent().afterTime() shouldBe
                "Session state:\nIntent: Talk it through\n" +
                "Statements you recorded in this session:\n- Julius is his name.\n- Julius speaks Dutch.\n\nPush back hard"
        }

        test("a session the user opens without Onboarding is empty, also after an Onboarding session") {
            openSession(onboarding = true)
            val session = json.readTree(openSession(onboarding = false).body())

            session["messages"].size() shouldBe 0
            session["openedAt"].asString().shouldNotBeNull()
        }

        test("Onboarding can be opened again") {
            openSession(onboarding = true)
            val again = json.readTree(openSession(onboarding = true).body())

            again["messages"].size() shouldBe 1
        }

        test("a clientGroupRef maps to one session") {
            val ref = "\"group-${UUID.randomUUID()}\""

            val first = json.readTree(post(sendMessages(null, ref, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "a"))).body())
            val second = json.readTree(post(sendMessages(null, ref, message(UUID.randomUUID().toString(), "2026-09-23T06:02:00Z", "b"))).body())

            second["sessionId"] shouldBe first["sessionId"]
        }

        test("a resent message is accepted but stored and answered once") {
            val id = UUID.randomUUID().toString()
            val sessionId = json.readTree(post(sendMessages(null, null, message(id, "2026-09-23T06:00:00Z", "once"))).body())["sessionId"].asString()
            awaitMessages(sessionId, 2)

            val resent = post(sendMessages("\"$sessionId\"", null, message(id, "2026-09-23T06:00:00Z", "once")))

            json.readTree(resent.body())["accepted"].strings() shouldContainExactly listOf(id)
            getSession(sessionId).second.shouldNotBeNull()["messages"].size() shouldBe 2
        }

        test("a message repeated within one batch is stored and answered once") {
            val id = UUID.randomUUID().toString()
            val twice = message(id, "2026-09-23T06:00:00Z", "twice")

            val sessionId = json.readTree(post(sendMessages(null, null, twice, twice)).body())["sessionId"].asString()

            val session = awaitMessages(sessionId, 2)
            session["messages"].values().map { it["text"].asString() } shouldContainExactly listOf("twice", STUB_REPLY)
            session["messages"][1]["answers"].strings() shouldContainExactly listOf(id)
        }

        test("an unknown session is a bad request") {
            val response = post(sendMessages("\"no-such-session\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "x")))

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "unknown-session"
        }

        test("a messageId that is not a lowercase uuid is a bad request") {
            val response = post(sendMessages(null, null, message("not-a-uuid", "2026-09-23T06:00:00Z", "x")))

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "invalid-fields"
        }

        test("a Fact from a closed session is recalled in a later session on the same thread") {
            extractions["We move house in March"] = extraction("House move", listOf("The move is planned for March."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-16T08:00:00Z", "We move house in March"))).body())["sessionId"].asString()
            awaitThread(a, "House move")
            close(a).statusCode() shouldBe 200

            extractions["Back to the move"] = extraction("house move", emptyList())
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T08:00:00Z", "Back to the move"))).body())["sessionId"].asString()

            val reply = awaitMessages(b, 2)["messages"][1]
            reply["recalled"].values().map { it["statement"].asString() } shouldContainExactly listOf("The move is planned for March.")
            val current = replyRequests().last().lastContent()
            current shouldContain "Threads that match this conversation:\n- House move"
            current shouldContain
                "\n\nFacts the user stated earlier, one per line (date · provenance · statement):\n2026-09-16 · asserted · The move is planned for March.\n\nBack to the move"
        }

        test("the session state a reply sees is the one the previous Extraction wrote, without Statements outside Onboarding") {
            val thread = "State ${UUID.randomUUID()}"
            extractions["Plan the week"] = extraction(thread, listOf("Quokka rota agreed."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T08:00:00Z", "Plan the week"))).body())["sessionId"].asString()
            awaitThread(a, thread)

            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-23T08:01:00Z", "Monday first")))

            awaitMessages(a, 4)
            replyRequests().single { it.lastContent().endsWith("Monday first") }.lastContent().sessionStateOnwards() shouldBe
                "Session state:\nIntent: Talk it through\n\nMonday first"
        }

        test("two batches sent back to back to one Session run in order, and reply 2 sees the session state Extraction 1 wrote") {
            val first = "Order one ${UUID.randomUUID()}"
            val second = "Order two ${UUID.randomUUID()}"
            extractions[first] = extraction("", emptyList())
            // Without the order, reply 2 is answered while Extraction 1 waits.
            slowExtractions += first
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T08:00:00Z", first))).body())["sessionId"].asString()
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-23T08:00:01Z", second)))

            eventually(5.seconds) {
                answeredRequests.mapNotNull { request ->
                    if (request.has("response_format")) {
                        extractionInput(request).takeIf { it == first || it == second }?.let { "Extraction $it" }
                    } else {
                        listOf(first, second).find(request.lastContent()::endsWith)?.let { "reply $it" }
                    }
                } shouldContainExactly listOf("reply $first", "Extraction $first", "reply $second", "Extraction $second")
            }
            // Recall sends no request to the model. Reply 2 sees the state Extraction 1 wrote, so Recall 2 ran after Extraction 1.
            replyRequests().single { it.lastContent().endsWith(second) }.lastContent().afterTime() shouldBe "Session state:\nIntent: Talk it through\n\n$second"
        }

        test("a constraint the user took back leaves the session state, and the next reply is asked to name it") {
            extractions["Plan a trip. No flights, please."] = extraction("", emptyList(), constraints = listOf(0 to "No flights"))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T08:00:00Z", "Plan a trip. No flights, please."))).body())["sessionId"].asString()
            eventually(5.seconds) { sessionStates.find(SessionId(a)).shouldNotBeNull().constraints shouldContainExactly listOf("No flights") }

            extractions["Flying is fine after all"] = extraction("", emptyList(), retracted = listOf(0))
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-23T08:01:00Z", "Flying is fine after all")))
            eventually(5.seconds) { sessionStates.find(SessionId(a)).shouldNotBeNull().removedConstraints shouldContainExactly listOf("No flights") }
            extractionRequests().single { it["messages"].values().last()["content"].asString().contains("[0] Flying is fine after all") }["messages"].values().last()["content"].asString() shouldContain
                "Current constraints:\n[0] No flights\n"

            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-23T08:02:00Z", "Where to?")))
            awaitMessages(a, 6)
            replyRequests().single { it.lastContent().endsWith("Where to?") }.lastContent().sessionStateOnwards() shouldBe
                "Session state:\nIntent: Talk it through\nConstraints the user took back. Name each one in your reply, so the user can correct it:\n- No flights\n\nWhere to?"
        }

        test("a long input gets one reply, and one Extraction per chunk in order, each continuing the reply's conversation") {
            // Six paragraphs of 1,715 estimated tokens: each is a chunk of at most 2,000, and together they pass part 7's limit of 8,100.
            val paragraphs = (1..6).map { "Paragraph $it ${UUID.randomUUID()} ".padEnd(6_000, 'w') }
            val statement = "Chunked ${UUID.randomUUID()}"
            extractions[paragraphs[1]] = extraction("", listOf(statement))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T08:00:00Z", paragraphs.joinToString("\\n\\n")))).body())["sessionId"].asString()

            val session = awaitMessages(a, 2)
            val longId = UUID.fromString(session["messages"][0]["messageId"].asString())
            awaitStatements(statement)
            val requests = eventually(5.seconds) { extractionRequests().filter { request -> paragraphs.any { request.lastContent().contains("[0] $it") } }.also { it.size shouldBe 6 } }
            requests.map { request -> paragraphs.indexOfFirst { request.lastContent().contains("Messages:\n[0] $it") } } shouldContainExactly (0..5).toList()
            requests.forEachIndexed { index, request -> request.lastContent() shouldContain "part ${index + 1} of 6" }
            val reply = replyRequests().single { request -> request["messages"].values().any { it["content"].asString().endsWith(paragraphs.last()) } }
            requests.map { request -> request["messages"].values().toList().dropLast(2) }.toSet() shouldBe setOf(reply["messages"].values().toList())
            facts.findByMessages(listOf(MessageId(longId))).map { it.statement } shouldContainExactly listOf(statement)
            sessions.pendingExtractions().none { it.sessionId == SessionId(a) } shouldBe true
        }

        test("a Fact from another thread is recalled when the user's words match it") {
            val family = "Family ${UUID.randomUUID()}"
            extractions["My sister Anouk lives in Lisbon"] = extraction(family, listOf("Anouk lives in Lisbon."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-02T08:00:00Z", "My sister Anouk lives in Lisbon"))).body())["sessionId"].asString()
            awaitThread(a, family)
            close(a)

            val travel = "Travel ${UUID.randomUUID()}"
            extractions["Plan a trip"] = extraction(travel, emptyList())
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-09T08:00:00Z", "Plan a trip"))).body())["sessionId"].asString()
            awaitThread(b, travel)
            post(sendMessages("\"$b\"", null, message(UUID.randomUUID().toString(), "2026-09-09T08:01:00Z", "Maybe Lisbon")))

            awaitMessages(b, 4)["messages"][3]["recalled"].values().map { it["statement"].asString() } shouldContainExactly listOf("Anouk lives in Lisbon.")
            val current = replyRequests().single { it["messages"].values().last()["content"].asString().endsWith("Maybe Lisbon") }["messages"].values().last()["content"].asString()
            // The close of session a writes a Thread summary for the family Thread in the background; it may follow the name.
            current shouldContain "The thread of this conversation:\n- $travel\n\nOther threads that match this conversation:\n- $family\n"
        }

        test("the user's earlier Messages in the session take part in the search") {
            val bikes = "Bikes ${UUID.randomUUID()}"
            extractions["Gerrit fixes bikes"] = extraction(bikes, listOf("Gerrit fixes bikes."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-02T08:00:00Z", "Gerrit fixes bikes"))).body())["sessionId"].asString()
            awaitThread(a, bikes)
            close(a)

            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-09T08:00:00Z", "Ask Gerrit"))).body())["sessionId"].asString()
            awaitMessages(b, 2)
            post(sendMessages("\"$b\"", null, message(UUID.randomUUID().toString(), "2026-09-09T08:01:00Z", "yes, and when?")))

            awaitMessages(b, 4)["messages"][3]["recalled"].values().map { it["statement"].asString() } shouldContainExactly listOf("Gerrit fixes bikes.")
        }

        test("a Fact from a Message in part 5 is not recalled; a Fact from another Session is") {
            val family = "Family ${UUID.randomUUID()}"
            extractions["Ysolde moved to Porto"] = extraction(family, listOf("Ysolde lives in Porto."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-02T08:00:00Z", "Ysolde moved to Porto"))).body())["sessionId"].asString()
            awaitThread(a, family)
            close(a)

            extractions["Ysolde visits in June"] = extraction(family, listOf("Ysolde visits in June."))
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-09T08:00:00Z", "Ysolde visits in June"))).body())["sessionId"].asString()
            awaitThread(b, family)
            post(sendMessages("\"$b\"", null, message(UUID.randomUUID().toString(), "2026-09-09T08:01:00Z", "Where does Ysolde stay?")))

            val recalled = awaitMessages(b, 4)["messages"][3]["recalled"].values().map { it["statement"].asString() }
            recalled shouldContain "Ysolde lives in Porto."
            recalled shouldNotContain "Ysolde visits in June."
        }

        test("a Fact from a Message that has left part 5 is recalled") {
            val thread = "Clocks ${UUID.randomUUID()}"
            // Two Messages of about 7,000 tokens each do not fit part 5 together, so the first one leaves it.
            val first = "Bartholomeus repairs clocks. " + "filler ".repeat(3400)
            extractions[first] = extraction(thread, listOf("Bartholomeus repairs clocks."))
            val c = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-04T08:00:00Z", first))).body())["sessionId"].asString()
            awaitThread(c, thread)
            post(sendMessages("\"$c\"", null, message(UUID.randomUUID().toString(), "2026-09-04T08:01:00Z", "More " + "filler ".repeat(3400))))
            awaitMessages(c, 4)
            post(sendMessages("\"$c\"", null, message(UUID.randomUUID().toString(), "2026-09-04T08:02:00Z", "Ask Bartholomeus")))

            awaitMessages(c, 6)["messages"][5]["recalled"].values().map { it["statement"].asString() } shouldContain "Bartholomeus repairs clocks."
            replyRequests().last()["messages"].values().drop(1).none { it["content"].asString() == first } shouldBe true
        }

        test("a superseded Fact is not recalled; its successor is") {
            val thread = "Job ${UUID.randomUUID()}"
            extractions["I start at Acme"] = extraction(thread, listOf("I start at Acme."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-01T08:00:00Z", "I start at Acme"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            extractionsFor["Not Acme, Globex"] = { extraction(thread, listOf("I start at Globex."), supersedes = listOf(knownFact(it, "I start at Acme."))) }
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-02T08:00:00Z", "Not Acme, Globex")))
            awaitStatements("2026-09-01 08:00 – 2026-09-02 08:00 · asserted · I start at Acme. ·")
            close(a)

            extractions["Start date?"] = extraction(thread, emptyList())
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-10T08:00:00Z", "Start date?"))).body())["sessionId"].asString()

            awaitMessages(b, 2)["messages"][1]["recalled"].values().map { it["statement"].asString() } shouldContainExactly listOf("I start at Globex.")
        }

        test("Recall merges a Fact that matches by keyword only with one that matches by embedding only") {
            val thread = "Commute ${UUID.randomUUID()}"
            vectors["I cycle to the office."] = listOf(1f, 0f, 0f)
            vectors["Commute tips?"] = listOf(0.9f, 0.1f, 0f)
            extractions["Cycling to the office"] = extraction(thread, listOf("I cycle to the office.", "Sara collects tips."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-02T08:00:00Z", "Cycling to the office"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            close(a)

            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-09T08:00:00Z", "Commute tips?"))).body())["sessionId"].asString()

            awaitMessages(b, 2)["messages"][1]["recalled"].values().map { it["statement"].asString() } shouldContainExactly
                listOf("Sara collects tips.", "I cycle to the office.")
        }

        test("without the embedding model, a Fact is saved without an embedding and Recall uses the keyword search") {
            val thread = "Boats ${UUID.randomUUID()}"
            val id = UUID.randomUUID().toString()
            embeddingsDown = true
            try {
                extractions["Pieter sails"] = extraction(thread, listOf("Pieter sails."))
                val a = json.readTree(post(sendMessages(null, null, message(id, "2026-09-02T08:00:00Z", "Pieter sails"))).body())["sessionId"].asString()
                awaitThread(a, thread)
                close(a)

                facts.findByMessages(listOf(MessageId(UUID.fromString(id)))).single().embedding.shouldBeNull()
                val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-09T08:00:00Z", "Pieter?"))).body())["sessionId"].asString()
                awaitMessages(b, 2)["messages"][1]["recalled"].values().map { it["statement"].asString() } shouldContainExactly listOf("Pieter sails.")
            } finally {
                embeddingsDown = false
            }
        }

        test("a new Statement gets its embedding, and a Correct replaces it with the embedding of the new text") {
            val thread = "Office ${UUID.randomUUID()}"
            val id = UUID.randomUUID().toString()
            vectors["I joined Initek."] = listOf(0f, -1f, 0f)
            vectors["I joined Initech."] = listOf(-1f, 0f, 0f)
            extractions["I joined Initek"] = extraction(thread, listOf("I joined Initek."))
            val a = json.readTree(post(sendMessages(null, null, message(id, "2026-07-01T08:00:00Z", "I joined Initek"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            facts.findByMessages(listOf(MessageId(UUID.fromString(id)))).single().embedding shouldBe floatArrayOf(0f, -1f, 0f)

            extractionsFor["Initech, with ch"] = { extraction(thread, emptyList(), corrects = listOf(knownFact(it, "I joined Initek.") to "I joined Initech.")) }
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-07-01T08:01:00Z", "Initech, with ch")))

            awaitStatements("2026-07-01 08:00 – current · asserted · I joined Initech. ·")
            facts.findByMessages(listOf(MessageId(UUID.fromString(id)))).single().embedding shouldBe floatArrayOf(-1f, 0f, 0f)
        }

        test("the Audit Export starts with the index and pairs an extracted Statement with its Message") {
            val thread = "Boat ${UUID.randomUUID()}"
            extractions["I sail on Sundays"] = extraction(thread, listOf("I sail on Sundays."))
            val id = UUID.randomUUID().toString()
            val a = json.readTree(post(sendMessages(null, null, message(id, "2026-09-03T08:00:00Z", "I sail on Sundays"))).body())["sessionId"].asString()
            awaitMessages(a, 2)

            val pages = audit()["pages"].values().toList()
            pages.first()["title"].asString() shouldBe "Index"
            val session = pages.single { it["title"].asString() == "Session 2026-09-03 ${a.take(4)}" }
            session["path"].asString() shouldBe "Sessions/Session 2026-09-03 ${a.take(4)}.md"
            session["markdown"].asString() shouldContain "> I sail on Sundays\n\nStatements:\n\n- 2026-09-03 08:00 – current · asserted · I sail on Sundays."
            session["markdown"].asString() shouldContain "## User · ${id.take(8)}"
        }

        test("a thread name is reused regardless of case") {
            val thread = "Garden ${UUID.randomUUID()}"
            extractions["Plant roses"] = extraction(thread, listOf("I plant roses."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-01T08:00:00Z", "Plant roses"))).body())["sessionId"].asString()
            awaitThread(a, thread)

            extractions["Roses again"] = extraction(thread.uppercase(), emptyList())
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-08T08:00:00Z", "Roses again"))).body())["sessionId"].asString()

            awaitThread(b, thread)["messages"][1]["recalled"].values().map { it["statement"].asString() } shouldContainExactly listOf("I plant roses.")
        }

        test("a supersede index outside the listed facts is ignored") {
            val thread = "Car ${UUID.randomUUID()}"
            extractions["I drive a Volvo"] = extraction(thread, listOf("I drive a Volvo."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-01T08:00:00Z", "I drive a Volvo"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            extractions["Also a bike"] = extraction(thread, listOf("I ride a bike."), supersedes = listOf(7))

            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-02T08:00:00Z", "Also a bike")))

            awaitMessages(a, 4)
            awaitStatements("I ride a bike.") shouldContain "2026-09-01 08:00 – current · asserted · I drive a Volvo. ·"
        }

        test("the Extraction turn continues the reply's conversation") {
            val text = "Extraction turn ${UUID.randomUUID()}"
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-01T08:00:00Z", text))).body())["sessionId"].asString()
            awaitMessages(a, 2)

            val reply = eventually(5.seconds) { replyRequests().single { it["messages"].values().last()["content"].asString().endsWith(text) } }
            val extraction = eventually(5.seconds) { extractionRequests().single { it["messages"].values().last()["content"].asString().contains("[0] $text") } }
            val turns = extraction["messages"].values().map { it["role"].asString() to it["content"].asString() }
            turns.dropLast(2) shouldContainExactly reply["messages"].values().map { it["role"].asString() to it["content"].asString() }
            turns[turns.size - 2] shouldBe ("assistant" to STUB_REPLY)
            turns.last().first shouldBe "user"
            turns.last().second shouldContain "Messages:\n[0] $text"
            extraction["response_format"]["json_schema"]["name"].asString() shouldBe "extraction"
        }

        test("a Statement points to the Message of the batch it came from") {
            val first = "Batch start ${UUID.randomUUID()}"
            extractions[first] = extraction("Batch ${UUID.randomUUID()}", listOf("I bought a canoe."), message = 1)
            post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-08-01T08:00:00Z", first), message(UUID.randomUUID().toString(), "2026-08-02T08:00:00Z", "and a paddle")))

            awaitStatements("2026-08-02 08:00 – current · asserted · I bought a canoe. ·")
        }

        test("a Correct rewrites the Statement in place and closes nothing") {
            val thread = "Work ${UUID.randomUUID()}"
            extractions["I joined Akme"] = extraction(thread, listOf("I joined Akme."))
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-07-01T08:00:00Z", "I joined Akme"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            extractionsFor["Acme, with a c"] = { extraction(thread, emptyList(), corrects = listOf(knownFact(it, "I joined Akme.") to "I joined Acme.")) }
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-07-01T08:01:00Z", "Acme, with a c")))

            awaitStatements("2026-07-01 08:00 – current · asserted · I joined Acme. ·") shouldNotContain "Akme"
        }

        test("a failed extraction still gets a reply") {
            extractions["Garbled"] = "not json"
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-01T08:00:00Z", "Garbled"))).body())["sessionId"].asString()

            val session = awaitMessages(a, 2)
            session["messages"][1]["text"].asString() shouldBe STUB_REPLY
            session["thread"].isNull shouldBe true
        }

        test("a Preference has no Thread, shows in part 2 of a later reply, is not recalled there, and is a known Fact to Extraction") {
            val thread = "Intro ${UUID.randomUUID()}"
            extractions["Call me Jules"] = extraction(thread, listOf("I want to be called Jules."), preference = true)
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-03T08:00:00Z", "Call me Jules"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            close(a)
            facts.findCurrentPreferences().single { it.statement == "I want to be called Jules." }.threadId.shouldBeNull()

            val text = "Jules ${UUID.randomUUID()}"
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-10T08:00:00Z", text))).body())["sessionId"].asString()

            awaitMessages(b, 2)["messages"][1]["recalled"].size() shouldBe 0
            val system = replyRequests().single { it.lastContent().afterTime() == text }["messages"][0]["content"].asString()
            system shouldContain "The user's preferences, one per line (date · provenance · statement):\n2026-09-03 · asserted · I want to be called Jules."
            val instruction = eventually(5.seconds) { extractionRequests().single { it["messages"].values().last()["content"].asString().contains("[0] $text") } }
            instruction["messages"].values().last()["content"].asString().substringAfter("Known facts:") shouldContain "I want to be called Jules."
        }

        test("Backstory has no Thread, shows in part 2 of a later reply, is not recalled there, and Correct, Supersede and Erase change what the next reply sees") {
            val thread = "Work ${UUID.randomUUID()}"
            val header = "What the user has told you about their life, one per line (date · provenance · statement). Let it shape your replies; do not recite it:"
            extractions["I work at Akme"] = extraction(thread, listOf("I work at Akme."), backstory = true)
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-05T08:00:00Z", "I work at Akme"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            val akme = facts.findCurrentBackstory().single { it.statement == "I work at Akme." }
            akme.part shouldBe ModelPart.BACKSTORY
            akme.threadId.shouldBeNull()

            extractionsFor["Acme, with a c"] = { extraction(thread, emptyList(), corrects = listOf(knownFact(it, "I work at Akme.") to "I work at Acme.")) }
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-05T08:01:00Z", "Acme, with a c")))
            eventually(5.seconds) { facts.findCurrentBackstory().map { it.statement } shouldContain "I work at Acme." }
            extractionsFor["I left Acme for Globex"] = { extraction(thread, listOf("I work at Globex."), supersedes = listOf(knownFact(it, "I work at Acme.")), backstory = true) }
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-06T08:00:00Z", "I left Acme for Globex")))
            val globex = eventually(5.seconds) { facts.findCurrentBackstory().single { it.statement == "I work at Globex." } }
            close(a)

            val text = "Hello ${UUID.randomUUID()}"
            val b = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-12T08:00:00Z", text))).body())["sessionId"].asString()
            awaitMessages(b, 2)["messages"][1]["recalled"].values().map { it["statement"].asString() } shouldNotContain "I work at Globex."
            val system = replyRequests().single { it.lastContent().afterTime() == text }["messages"][0]["content"].asString()
            system shouldContain "$header\n2026-09-06 · asserted · I work at Globex."
            system shouldNotContain "Akme"
            system shouldNotContain "I work at Acme."

            context.getBean(EraseService::class.java).erase(globex.id)
            val after = "Hello again ${UUID.randomUUID()}"
            post(sendMessages("\"$b\"", null, message(UUID.randomUUID().toString(), "2026-09-12T08:01:00Z", after)))
            awaitMessages(b, 4)
            replyRequests().single { it.lastContent().afterTime() == after }["messages"][0]["content"].asString() shouldNotContain "Globex"
        }

        test("a Term is bound to the Thread of its Extraction, shows in part 3 of the next reply, is not recalled there, and is a known Fact to Extraction") {
            val thread = "Work ${UUID.randomUUID()}"
            val id = UUID.randomUUID().toString()
            extractions["At work a PI is a program increment"] = extraction(thread, listOf("At work, a PI is a program increment."), term = true)
            val a = json.readTree(post(sendMessages(null, null, message(id, "2026-09-04T08:00:00Z", "At work a PI is a program increment"))).body())["sessionId"].asString()
            awaitThread(a, thread)
            val term = facts.findByMessages(listOf(MessageId(UUID.fromString(id)))).single()
            term.part shouldBe ModelPart.TERM
            facts.findCurrentTerms(term.threadId.shouldNotBeNull()) shouldContainExactly listOf(term)

            val text = "When does the PI end ${UUID.randomUUID()}"
            post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-04T08:01:00Z", text)))

            awaitMessages(a, 4)["messages"][3]["recalled"].values().map { it["statement"].asString() } shouldNotContain "At work, a PI is a program increment."
            val current = replyRequests().single { it["messages"].values().last()["content"].asString().endsWith(text) }["messages"].values().last()["content"].asString()
            current shouldContain "The thread of this conversation:\n- $thread\n\nLexicon of $thread, one term per line (date · provenance · statement):\n2026-09-04 · asserted · At work, a PI is a program increment."
            val instruction = eventually(5.seconds) { extractionRequests().single { it["messages"].values().last()["content"].asString().contains("[0] $text") } }
            instruction["messages"].values().last()["content"].asString().substringAfter("Known facts:") shouldContain "At work, a PI is a program increment."
        }

        test("a Term without a Thread is stored as an ordinary Fact") {
            val id = UUID.randomUUID().toString()
            extractions["A tutti is the whole choir"] = extraction("", listOf("A tutti is the whole choir."), term = true)
            post(sendMessages(null, null, message(id, "2026-09-05T08:00:00Z", "A tutti is the whole choir")))

            val stored = eventually(5.seconds) { facts.findByMessages(listOf(MessageId(UUID.fromString(id)))).single() }
            stored.part.shouldBeNull()
        }

        test("a clientGroupRef of a closed session takes no new messages") {
            val ref = "\"group-${UUID.randomUUID()}\""
            val a = json.readTree(post(sendMessages(null, ref, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "x"))).body())["sessionId"].asString()
            close(a)

            val response = post(sendMessages(null, ref, message(UUID.randomUUID().toString(), "2026-09-23T06:01:00Z", "y")))

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "session-closed"
        }

        test("a closed session takes no new messages") {
            val a = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "x"))).body())["sessionId"].asString()
            val closedAt = json.readTree(close(a).body())["closedAt"].asString()
            json.readTree(close(a).body())["closedAt"].asString() shouldBe closedAt

            val response = post(sendMessages("\"$a\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:01:00Z", "y")))

            response.statusCode() shouldBe 400
            json.readTree(response.body())["code"].asString() shouldBe "session-closed"
        }

        test("the first Extraction names the Session, and a later one does not rename it") {
            extractions["Help me choose a bike"] = extraction("Bikes", emptyList(), title = "Choosing a bike")
            val sessionId = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "Help me choose a bike"))).body())["sessionId"].asString()
            awaitThread(sessionId, "Bikes")["title"].asString() shouldBe "Choosing a bike"

            extractions["And insurance?"] = extraction("Bikes", emptyList(), title = "Bike insurance")
            post(sendMessages("\"$sessionId\"", null, message(UUID.randomUUID().toString(), "2026-09-23T06:05:00Z", "And insurance?")))
            awaitMessages(sessionId, 4)
            eventually(5.seconds) { sessionStates.find(SessionId(sessionId)).shouldNotBeNull().intent shouldBe "Talk it through" }

            getSession(sessionId).second.shouldNotBeNull()["title"].asString() shouldBe "Choosing a bike"
            extractionRequests().last()["response_format"]["json_schema"]["schema"]["required"].strings() shouldContain "title"
        }

        test("the Session list names each Session the user spoke in, newest first") {
            val thread = "List ${UUID.randomUUID()}"
            extractions["Plan the garden"] = extraction(thread, emptyList(), title = "Planning the garden")
            val older = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), Instant.now().toString(), "Plan the garden"))).body())["sessionId"].asString()
            awaitThread(older, thread)
            close(older)
            val newer = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), Instant.now().toString(), "Unnamed yet"))).body())["sessionId"].asString()
            awaitMessages(newer, 2)
            val silent = json.readTree(openSession(onboarding = false).body())["sessionId"].asString()
            val onboarding = json.readTree(openSession(onboarding = true).body())["sessionId"].asString()

            val listed = listSessions()

            val ids = listed.values().map { it["sessionId"].asString() }
            ids shouldNotContain silent
            ids shouldNotContain onboarding
            ids.take(2) shouldContainExactly listOf(newer, older)
            listed[0]["title"].isNull shouldBe true
            listed[0]["closedAt"].isNull shouldBe true
            listed[1]["title"].asString() shouldBe "Planning the garden"
            listed[1]["thread"].asString() shouldBe thread
            listed[1]["closedAt"].isNull shouldBe false
        }

        test("the Audit Export shows the title of a Session") {
            extractions["Sort out the attic"] = extraction("Attic ${UUID.randomUUID()}", emptyList(), title = "Sorting out the attic")
            val sessionId = json.readTree(post(sendMessages(null, null, message(UUID.randomUUID().toString(), "2026-09-23T06:00:00Z", "Sort out the attic"))).body())["sessionId"].asString()
            eventually(5.seconds) { getSession(sessionId).second.shouldNotBeNull()["title"].isNull shouldBe false }

            audit()["pages"].values().map { it["markdown"].asString() }.single { it.contains("Sort out the attic") } shouldContain "Title: Sorting out the attic"
        }

        test("an unknown session is not found") {
            val (status, body) = getSession("no-such-session")

            status shouldBe 404
            body.shouldNotBeNull()["code"].asString() shouldBe "session-not-found"
        }
    }

    private fun JsonNode.strings(): List<String> = values().map { it.asString() }

    /** The text of a current Message after the time line that leads it (ADR 0018); other text as it is. */
    private fun String.afterTime(): String = if (startsWith("Current time: ")) substringAfter("\n\n") else this

    /** Part 6 onwards of a current Message, regardless of whether parts 3 and 4 (PER-74) precede it. */
    private fun String.sessionStateOnwards(): String = "Session state:" + substringAfter("\n\nSession state:")

    private fun message(id: String, authoredAt: String, text: String, braindump: Boolean = false) =
        """{"role":"USER","messageId":"$id","authoredAt":"$authoredAt","text":"$text"${if (braindump) ",\"braindump\":true" else ""}}"""

    private fun sendMessages(sessionId: String?, clientGroupRef: String?, vararg messages: String) =
        """{"sessionId":$sessionId,"clientGroupRef":$clientGroupRef,"messages":[${messages.joinToString(",")}]}"""

    private fun extraction(
        thread: String,
        statements: List<String>,
        supersedes: List<Int> = emptyList(),
        corrects: List<Pair<Int, String>> = emptyList(),
        message: Int = 0,
        preference: Boolean = false,
        term: Boolean = false,
        backstory: Boolean = false,
        constraints: List<Pair<Int, String>> = emptyList(),
        retracted: List<Int> = emptyList(),
        title: String = "",
    ) =
        json.writeValueAsString(
            mapOf(
                "thread" to thread,
                "intent" to "Talk it through",
                "title" to title,
                "statements" to statements.map { mapOf("message" to message, "text" to it, "preference" to preference, "term" to term, "backstory" to backstory) },
                "supersedes" to supersedes,
                "corrects" to corrects.map { (fact, statement) -> mapOf("fact" to fact, "statement" to statement) },
                "constraints" to constraints.map { (index, text) -> mapOf("message" to index, "text" to text) },
                "retracted" to retracted,
            ),
        )

    /** The number the Extraction instruction gives the known Fact with [statement]. Recall decides the numbering. */
    private fun knownFact(instruction: String, statement: String): Int =
        instruction.substringAfter("Known facts:\n").lines().first { it.endsWith("] $statement") }.substringAfter("[").substringBefore("]").toInt()

    // A close writes Thread summaries in the background; those requests are not replies.
    private fun replyRequests() =
        omlxRequests.filter { !it.has("response_format") && !it["messages"][0]["content"].asString().startsWith(ThreadSummaryPrompts.INSTRUCTION_START) }

    private fun extractionRequests() = omlxRequests.filter { it.has("response_format") }

    private fun openSession(onboarding: Boolean): HttpResponse<String> =
        http.send(
            HttpRequest
                .newBuilder(URI("http://localhost:$port/sessions"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString("""{"onboarding":$onboarding}"""))
                .build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    private fun close(id: String): HttpResponse<String> =
        http.send(HttpRequest.newBuilder(URI("http://localhost:$port/sessions/$id/close")).POST(HttpRequest.BodyPublishers.noBody()).build(), HttpResponse.BodyHandlers.ofString())

    private fun listSessions(): JsonNode =
        json.readTree(http.send(HttpRequest.newBuilder(URI("http://localhost:$port/sessions")).build(), HttpResponse.BodyHandlers.ofString()).body())

    /** The Audit Export's page about the user: every Statement about the user, with its interval and provenance, and no Message. */
    private fun statements(): String = audit()["pages"].values().single { it["title"].asString() == "The user" }["markdown"].asString()

    private fun audit(): JsonNode =
        json.readTree(http.send(HttpRequest.newBuilder(URI("http://localhost:$port/audit")).build(), HttpResponse.BodyHandlers.ofString()).body())

    private fun post(body: String): HttpResponse<String> =
        http.send(
            HttpRequest
                .newBuilder(URI("http://localhost:$port/messages"))
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body))
                .build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    private fun getSession(id: String): Pair<Int, JsonNode?> {
        val response = http.send(HttpRequest.newBuilder(URI("http://localhost:$port/sessions/$id")).build(), HttpResponse.BodyHandlers.ofString())
        return response.statusCode() to response.body().takeIf { it.isNotEmpty() }?.let(json::readTree)
    }

    /** Extraction runs after the reply and sets the Thread last, so a set Thread means its Facts are stored. */
    private suspend fun awaitThread(sessionId: String, thread: String): JsonNode =
        eventually(5.seconds) {
            getSession(sessionId).second.shouldNotBeNull().also { it["thread"].asString() shouldBe thread }
        }

    private suspend fun awaitStatements(text: String): String =
        eventually(5.seconds) { statements().also { it shouldContain text } }

    private suspend fun awaitMessages(sessionId: String, count: Int): JsonNode =
        eventually(5.seconds) {
            getSession(sessionId).second.shouldNotBeNull().also { it["messages"].size() shouldBe count }
        }

    companion object {
        const val STUB_REPLY = "stub reply"
        private val omlxRequests = CopyOnWriteArrayList<JsonNode>()

        // The requests in the order the stub answered them.
        private val answeredRequests = CopyOnWriteArrayList<JsonNode>()

        // Extraction reply per message text; a message without an entry states nothing.
        private val extractions = ConcurrentHashMap<String, String>()
        // Extraction reply per message text, built from the instruction, for a reply that names a known Fact by its number.
        private val extractionsFor = ConcurrentHashMap<String, (String) -> String>()

        // Messages whose Extraction answers after a delay.
        private val slowExtractions = ConcurrentHashMap.newKeySet<String>()
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""

        // Embedding per Statement or query text (ADR 0017). Other Statements and other queries get vectors a
        // cosine distance of 1 apart, so they never match by embedding.
        private val vectors = ConcurrentHashMap<String, List<Float>>()

        @Volatile
        private var embeddingsDown = false

        private val omlx =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/v1/embeddings") { exchange ->
                    val mapper = JsonMapper.builder().build()
                    val request = mapper.readTree(exchange.requestBody)
                    if (embeddingsDown) {
                        exchange.sendResponseHeaders(503, -1)
                        exchange.close()
                        return@createContext
                    }
                    val data =
                        request["input"].values().mapIndexed { index, input ->
                            val text = input.asString()
                            val vector =
                                if (text.startsWith("Instruct: ")) {
                                    vectors[text.substringAfter("\nQuery:")] ?: listOf(0f, 1f, 0f)
                                } else {
                                    vectors[text] ?: listOf(0f, 0f, 1f)
                                }
                            mapOf("index" to index, "embedding" to vector)
                        }
                    val reply = mapper.writeValueAsBytes(mapOf("data" to data))
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                createContext("/v1/chat/completions") { exchange ->
                    val mapper = JsonMapper.builder().build()
                    val request = mapper.readTree(exchange.requestBody).also(omlxRequests::add)
                    val content =
                        if (request.has("response_format")) {
                            val instruction = request.lastContent()
                            val input = extractionInput(request)
                            if (input in slowExtractions) Thread.sleep(500)
                            extractionsFor[input]?.invoke(instruction) ?: extractions[input] ?: NO_FACTS
                        } else {
                            STUB_REPLY
                        }
                    val reply = mapper.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to content)))))
                    answeredRequests.add(request)
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                }
                // Requests are answered in parallel, so a slow Extraction does not hold back a reply.
                executor = Executors.newVirtualThreadPerTaskExecutor()
                start()
            }

        private fun JsonNode.lastContent(): String = this["messages"].values().last()["content"].asString()

        // The text of the first Message an Extraction request reads.
        private fun extractionInput(request: JsonNode): String = request.lastContent().substringAfter("Messages:\n[0] ").substringBefore("\n")

        @JvmStatic
        @DynamicPropertySource
        fun properties(registry: DynamicPropertyRegistry) {
            registry.add("omlx.base-url") { "http://127.0.0.1:${omlx.address.port}" }
            registry.add("omlx.model") { "test-model" }
        }
    }
}
