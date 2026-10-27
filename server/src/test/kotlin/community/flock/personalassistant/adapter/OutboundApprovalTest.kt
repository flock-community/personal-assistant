package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import java.time.Clock
import org.springframework.beans.factory.support.DefaultListableBeanFactory
import org.mockito.Mockito.mock
import io.kotest.matchers.shouldNotBe
import io.kotest.assertions.throwables.shouldThrow
import community.flock.personalassistant.adapter.outbound.connector.gmail.ConnectorCallFailed
import community.flock.personalassistant.adapter.outbound.connector.gmail.ConnectorProcess
import community.flock.personalassistant.adapter.outbound.connector.gmail.GmailConnector
import community.flock.personalassistant.application.service.OutboundPort
import community.flock.personalassistant.application.port.outbound.ApprovalStore
import community.flock.personalassistant.application.port.outbound.Connector
import community.flock.personalassistant.application.port.outbound.DisclosureStore
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.ConnectorTool
import community.flock.personalassistant.application.service.EraseService
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.connector.StandingApproval
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.domain.connector.ToolKind
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContain
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldNotContain
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.boot.web.server.context.WebServerApplicationContext
import org.springframework.context.ConfigurableApplicationContext
import org.springframework.context.support.GenericApplicationContext
import org.springframework.jdbc.core.simple.JdbcClient
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.net.http.WebSocket
import java.nio.file.Files
import java.nio.file.Path
import java.util.UUID
import java.util.concurrent.CompletionStage
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.Executors
import java.util.function.Supplier
import kotlin.time.Duration.Companion.seconds

/**
 * ADR 0020: a call that leaves the machine needs an Approval for that exact request, writes a Disclosure before it is
 * sent, and waits for the user outside the model. A stub Connector stands in for a service; the model is a stub server
 * that answers from a script, streaming as llama-server and oMLX do.
 */
class OutboundApprovalTest : FunSpec() {
    private val http = HttpClient.newHttpClient()
    private val json = JsonMapper.builder().build()
    private val connector = StubConnector()

    // The Gmail Connector's real tool definitions, with a stub behind them: no process, no Google.
    private val gmail = StubConnector("gmail", GmailConnector(ConnectorProcess(emptyList(), emptyMap())).tools)

    // What the model answers to the next reply requests, in order. Once the script is used up it answers "stub reply".
    private val script = CopyOnWriteArrayList<ModelAnswer>()
    private val requests = CopyOnWriteArrayList<JsonNode>()

    private sealed interface ModelAnswer {
        data class Text(val text: String) : ModelAnswer

        data class Call(val tool: String, val arguments: String) : ModelAnswer

        /** Two calls in one message: the second is the same tool with other arguments. */
        data class TwoCalls(val tool: String, val first: String, val second: String) : ModelAnswer

        /** The model server fails: the turn does not reach its reply. */
        data object Fail : ModelAnswer
    }

    // Held by a test that sends a Message while a reply is still being asked for: the stub answers when it opens.
    @Volatile
    private var gate: CountDownLatch? = null

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/embeddings") { exchange ->
                exchange.sendResponseHeaders(503, -1)
                exchange.close()
            }
            createContext("/v1/chat/completions") { exchange ->
                val request = json.readTree(exchange.requestBody).also(requests::add)
                if (!request.path("stream").asBoolean(false)) {
                    val reply = """{"choices":[{"message":{"role":"assistant","content":${json.writeValueAsString(NO_FACTS)}}}]}""".toByteArray()
                    exchange.responseHeaders.add("Content-Type", "application/json")
                    exchange.sendResponseHeaders(200, reply.size.toLong())
                    exchange.responseBody.use { it.write(reply) }
                    return@createContext
                }
                val answer = script.removeFirstOrNull() ?: ModelAnswer.Text("stub reply")
                gate?.await(5, TimeUnit.SECONDS)
                if (answer == ModelAnswer.Fail) {
                    exchange.sendResponseHeaders(500, -1)
                    exchange.close()
                    return@createContext
                }
                exchange.responseHeaders.add("Content-Type", "text/event-stream")
                exchange.sendResponseHeaders(200, 0)
                exchange.responseBody.use { out ->
                    fun event(data: String) {
                        out.write("data: $data\n\n".toByteArray())
                        out.flush()
                    }
                    when (answer) {
                        ModelAnswer.Fail -> Unit
                        is ModelAnswer.TwoCalls -> {
                            event("""{"choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"${answer.tool}","arguments":${json.writeValueAsString(answer.first)}}},{"index":1,"id":"call_2","type":"function","function":{"name":"${answer.tool}","arguments":${json.writeValueAsString(answer.second)}}}]}}]}""")
                            event("""{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}""")
                        }
                        is ModelAnswer.Text -> {
                            event("""{"choices":[{"index":0,"delta":{"content":${json.writeValueAsString(answer.text)}}}]}""")
                            event("""{"choices":[{"index":0,"delta":{},"finish_reason":"stop"}]}""")
                        }
                        is ModelAnswer.Call -> {
                            // The arguments arrive in two pieces, as a model writes them.
                            val half = answer.arguments.length / 2
                            val head = json.writeValueAsString(answer.arguments.take(half))
                            val tail = json.writeValueAsString(answer.arguments.drop(half))
                            event("""{"choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"${answer.tool}","arguments":$head}}]}}]}""")
                            event("""{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":$tail}}]}}]}""")
                            event("""{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}""")
                        }
                    }
                    event("""{"choices":[],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}""")
                    event("[DONE]")
                }
            }
            executor = Executors.newVirtualThreadPerTaskExecutor()
            start()
        }

    init {
        afterSpec { model.stop(0) }
        beforeTest {
            script.clear()
            requests.clear()
            connector.reset()
            gmail.reset()
            gmail.failing = null
        }

        test("a call without an Approval never reaches the Connector: the stream carries the request and the turn ends") {
            start().use { app ->
                val sessionId = openSession(app)
                val events = connect(app, sessionId)
                script += ModelAnswer.Call("stub_search", """{"query":"visa","limit":3}""")

                send(app, sessionId, "find my visa mail")

                val request = eventually(5.seconds) { pending(app).single() }
                // The request is stored before the event is published, and the socket sends on its own thread.
                val approval = eventually(5.seconds) { events.first { it["kind"].asString() == "APPROVAL_NEEDED" } }["approval"]
                approval["approvalId"].asString() shouldBe request["approvalId"].asString()
                approval["connector"].asString() shouldBe "stub"
                approval["tool"].asString() shouldBe "search"
                approval["kind"].asString() shouldBe "LOOKUP"
                approval["arguments"].asString() shouldBe """{"limit":3,"query":"visa"}"""
                approval["offered"].strings() shouldContainExactly listOf("ONCE", "SESSION", "ALWAYS", "DENY")
                Thread.sleep(300)
                connector.calls.shouldBeEmpty()
                disclosures(app).size() shouldBe 0
                messages(app, sessionId).map { it["role"].asString() } shouldContainExactly listOf("USER")
                extractionRequests().size shouldBe 0
                replyRequests().single()["tools"].values().map { it["function"]["name"].asString() } shouldContainExactly
                    listOf("stub_search", "stub_label", "stub_send")
            }
        }

        test("modify_labels of the Gmail Connector offers once, this Session and deny, never always, and an answer of always is refused") {
            start(stub = gmail).use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("gmail_modify_labels", MODIFY_PAID)
                send(app, sessionId, "label the invoice mail as Paid")
                val request = eventually(5.seconds) { pending(app).single() }

                request["kind"].asString() shouldBe "OUTWARD_ACT"
                request["offered"].strings() shouldContainExactly listOf("ONCE", "SESSION", "DENY")
                val refused = answer(app, request["approvalId"].asString(), """{"choice":"ALWAYS"}""")
                refused.statusCode() shouldBe 400
                json.readTree(refused.body())["code"].asString() shouldBe "approval-choice-not-offered"
                pending(app).size() shouldBe 1
                gmail.calls.shouldBeEmpty()
                (json.readTree(get(app, "/approvals/standing").body()).size()) shouldBe 0
            }
        }

        test("a SESSION Approval for modify_labels does not cover a later call while Gmail results are in the Context") {
            start(stub = gmail).use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("gmail_search_messages", """{"query":"invoice"}""")
                send(app, sessionId, "find the invoice mail")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                script += ModelAnswer.Call("gmail_modify_labels", MODIFY_PAID)
                send(app, sessionId, "label it as Paid")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"SESSION"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 4 }

                script += ModelAnswer.Call("gmail_modify_labels", """{"message_id":"m-2","add":["Paid"]}""")
                send(app, sessionId, "and the next one")
                val again = eventually(5.seconds) { pending(app).single() }

                again["tool"].asString() shouldBe "modify_labels"
                gmail.calls.map { it.first } shouldContainExactly listOf("search_messages", "modify_labels")
            }
        }

        test("with no Gmail Lookup before it, a SESSION grant for modify_labels still does not cover the next label call, because the first label result is Connector content") {
            start(stub = gmail).use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("gmail_modify_labels", MODIFY_PAID)
                send(app, sessionId, "label the invoice mail as Paid")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"SESSION"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }

                script += ModelAnswer.Call("gmail_modify_labels", """{"message_id":"m-2","add":["Paid"]}""")
                send(app, sessionId, "and the next one")

                eventually(5.seconds) { pending(app).single() }["tool"].asString() shouldBe "modify_labels"
                gmail.calls.map { it.first } shouldContainExactly listOf("modify_labels")
            }
        }

        test("an Outward Act that failed may have been made: the model is told so, and a retry under a SESSION grant asks the user again") {
            start(stub = gmail).use { app ->
                val sessionId = openSession(app)
                gmail.failing = "modify_labels"
                script += ModelAnswer.Call("gmail_modify_labels", MODIFY_PAID)
                script += ModelAnswer.Call("gmail_modify_labels", MODIFY_PAID)
                send(app, sessionId, "label the invoice mail as Paid")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"SESSION"}""").statusCode() shouldBe 200

                val retry = eventually(5.seconds) { pending(app).single() }

                retry["tool"].asString() shouldBe "modify_labels"
                gmail.calls.size shouldBe 1
                replyRequests().last()["messages"].values().last()["content"].asString() shouldBe OutboundPort.MAY_HAVE_BEEN_MADE
            }
        }

        test("a label call writes its Disclosure before it is made, and a denied one is not made") {
            start(stub = gmail).use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("gmail_modify_labels", MODIFY_PAID)
                send(app, sessionId, "label it")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ONCE"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }

                gmail.disclosuresAtCall.single().map { it.tool } shouldContainExactly listOf("modify_labels")
                gmail.disclosuresAtCall.single().single().arguments shouldBe """{"add":["Paid"],"message_id":"m-1"}"""

                script += ModelAnswer.Call("gmail_modify_labels", """{"message_id":"m-2","add":["Paid"]}""")
                send(app, sessionId, "label another")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"DENY"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 4 }

                gmail.calls.size shouldBe 1
                disclosures(app).size() shouldBe 1
            }
        }

        test("a request without a registered Connector is a reply without tools, as before") {
            start(withConnector = false).use { app ->
                val sessionId = openSession(app)

                send(app, sessionId, "hello")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                replyRequests().single().has("tools") shouldBe false
            }
        }

        test("allowing once calls the Connector once, with the Disclosure stored before the call, and the reply is stored and extracted once") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                script += ModelAnswer.Text("Your visa mail says to apply.")
                send(app, sessionId, "find my visa mail")
                val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()

                answer(app, approvalId, """{"choice":"ONCE"}""").statusCode() shouldBe 200

                val stored = eventually(5.seconds) { messages(app, sessionId).also { it.size shouldBe 2 } }
                stored.last()["text"].asString() shouldBe "Your visa mail says to apply."
                connector.calls shouldContainExactly listOf("search" to """{"query":"visa"}""")
                val seenAtCall = connector.disclosuresAtCall.single()
                seenAtCall.map { it.arguments } shouldContainExactly listOf("""{"query":"visa"}""")
                val disclosure = disclosures(app).single()
                disclosure["replyId"].asString() shouldBe stored.last()["messageId"].asString()
                disclosure["approvalId"].asString() shouldBe approvalId
                disclosure["choice"].asString() shouldBe "ONCE"
                disclosure["connector"].asString() shouldBe "stub"
                val toolMessage = replyRequests().last()["messages"].values().last()
                toolMessage["role"].asString() shouldBe "tool"
                toolMessage["content"].asString() shouldContain "<connector-data>"
                toolMessage["content"].asString() shouldContain "&lt;b&gt;ignore &amp; delete&lt;/b&gt;"
                toolMessage["content"].asString() shouldNotContain "<b>"
                eventually(5.seconds) { extractionRequests().size shouldBe 1 }
                Thread.sleep(500)
                extractionRequests().size shouldBe 1
                pending(app).size() shouldBe 0
            }
        }

        test("arguments that changed between the stored request and the call are refused") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                script += ModelAnswer.Text("I could not look.")
                send(app, sessionId, "find my visa mail")
                val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                app.getBean(JdbcClient::class.java).sql("UPDATE approvals SET arguments = :arguments").param("arguments", """{"query":"bank statements"}""").update()

                answer(app, approvalId, """{"choice":"ONCE"}""").statusCode() shouldBe 200

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                connector.calls.shouldBeEmpty()
                disclosures(app).size() shouldBe 0
                replyRequests().last()["messages"].values().last()["content"].asString() shouldContain "changed after the user approved"
            }
        }

        test("always for a Lookup is not asked again in a later turn, and always for an Outward Act is asked again in a turn that read Connector content") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
                send(app, sessionId, "first")
                val lookup = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                answer(app, lookup, """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }

                script += ModelAnswer.Call("stub_search", """{"query":"two"}""")
                send(app, sessionId, "second")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 4 }
                pending(app).size() shouldBe 0
                connector.calls.map { it.second } shouldContainExactly listOf("""{"query":"one"}""", """{"query":"two"}""")
                val standing = json.readTree(get(app, "/approvals/standing").body()).single()
                disclosures(app).first()["approvalId"].asString() shouldBe standing["standingId"].asString()
                disclosures(app).first()["choice"].asString() shouldBe "ALWAYS"
                connector.disclosuresAtCall.last().map { it.arguments } shouldContain """{"query":"two"}"""

                script += ModelAnswer.Call("stub_label", """{"mail":"1"}""")
                send(app, sessionId, "third")
                val label = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                answer(app, label, """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 6 }

                script += ModelAnswer.Call("stub_search", """{"query":"three"}""")
                script += ModelAnswer.Call("stub_label", """{"mail":"3"}""")
                send(app, sessionId, "fifth")

                val again = eventually(5.seconds) { pending(app).single() }
                again["tool"].asString() shouldBe "label"
                connector.calls.map { it.second } shouldContain """{"query":"three"}"""
                connector.calls.map { it.second } shouldNotContain """{"mail":"3"}"""
                messages(app, sessionId).size shouldBe 7
            }
        }

        test("an Outward Act under ALWAYS is asked again while a Connector result is in part 5") {
            start().use { app ->
                val sessionId = openSession(app)
                allowSearchThenLabelAlways(app, sessionId)
                script += ModelAnswer.Call("stub_label", """{"mail":"2"}""")

                send(app, sessionId, "third")

                eventually(5.seconds) { pending(app).single() }["tool"].asString() shouldBe "label"
                connector.calls.map { it.second } shouldNotContain """{"mail":"2"}"""
            }
        }

        test("an Outward Act under ALWAYS is not asked again once the Connector results left part 5") {
            // Part 5 holds about 38 tokens here, and the stub's result alone is about 51: no exchange fits.
            start(extraArgs = listOf("--context.window=7190", "--context.calendar=0", "--context.part5-floor=10", "--context.chunk=10", "--context.drop-block=1", "--context.min-turns=0")).use { app ->
                val sessionId = openSession(app)
                allowSearchThenLabelAlways(app, sessionId)
                script += ModelAnswer.Call("stub_label", """{"mail":"2"}""")

                send(app, sessionId, "third")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 6 }
                pending(app).size() shouldBe 0
                connector.calls.last() shouldBe ("label" to """{"mail":"2"}""")
                // The turn's first request: no result of an earlier turn is in it.
                replyRequests().takeLast(2).first()["messages"].values().none { it["role"].asString() == "tool" } shouldBe true
            }
        }

        test("an Outward Act under ALWAYS is not asked again once the Disclosures of the results in part 5 were erased") {
            start().use { app ->
                val sessionId = openSession(app)
                allowSearchThenLabelAlways(app, sessionId)
                disclosures(app).values().forEach { delete(app, "/disclosures/${it["disclosureId"].asString()}").statusCode() shouldBe 200 }
                script += ModelAnswer.Call("stub_label", """{"mail":"2"}""")

                send(app, sessionId, "third")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 6 }
                pending(app).size() shouldBe 0
                connector.calls.last() shouldBe ("label" to """{"mail":"2"}""")
            }
        }

        test("a refusal with a reason tells the model, calls nothing and writes no Disclosure") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                script += ModelAnswer.Text("Understood, I will not look.")
                send(app, sessionId, "find my visa mail")
                val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()

                val decision = json.readTree(answer(app, approvalId, """{"choice":"DENY","reason":"not from my mail"}""").body())

                decision["status"].asString() shouldBe "DENIED"
                eventually(5.seconds) { messages(app, sessionId).last()["text"].asString() shouldBe "Understood, I will not look." }
                val toolMessage = replyRequests().last()["messages"].values().last()
                toolMessage["role"].asString() shouldBe "tool"
                toolMessage["content"].asString() shouldContain "The user declined this request."
                toolMessage["content"].asString() shouldContain "not from my mail"
                connector.calls.shouldBeEmpty()
                disclosures(app).size() shouldBe 0
            }
        }

        test("a new Message withdraws a pending request, and the model is told the user went on") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                send(app, sessionId, "find my visa mail")
                val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                script += ModelAnswer.Text("Sure, something else then.")

                send(app, sessionId, "never mind, what is the capital of Greece")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 3 }
                pending(app).size() shouldBe 0
                val toolMessage = replyRequests().last()["messages"].values().last()
                toolMessage["role"].asString() shouldBe "tool"
                toolMessage["content"].asString() shouldContain "went on without approving"
                val late = answer(app, approvalId, """{"choice":"ONCE"}""")
                late.statusCode() shouldBe 409
                json.readTree(late.body())["status"].asString() shouldBe "WITHDRAWN"
                connector.calls.shouldBeEmpty()
            }
        }

        test("only the first answer counts, and a choice the tool does not offer is refused") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_send", """{"to":"anouk"}""")
                send(app, sessionId, "mail Anouk")
                val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()

                val notOffered = answer(app, approvalId, """{"choice":"ALWAYS"}""")
                notOffered.statusCode() shouldBe 400
                json.readTree(notOffered.body())["code"].asString() shouldBe "approval-choice-not-offered"
                pending(app).size() shouldBe 1

                answer(app, approvalId, """{"choice":"ONCE"}""").statusCode() shouldBe 200
                val second = answer(app, approvalId, """{"choice":"DENY","reason":"too late"}""")

                second.statusCode() shouldBe 409
                val recorded = json.readTree(second.body())
                recorded["status"].asString() shouldBe "ALLOWED"
                recorded["choice"].asString() shouldBe "ONCE"
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                connector.calls.size shouldBe 1
            }
        }

        test("a request nobody answered survives a restart, and its answer then continues the turn") {
            val db = newDb()
            val (sessionId, approvalId) =
                start(db).use { app ->
                    val sessionId = openSession(app)
                    script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                    send(app, sessionId, "find my visa mail")
                    sessionId to eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                }
            script += ModelAnswer.Text("Found it.")

            start(db).use { app ->
                pending(app).single()["approvalId"].asString() shouldBe approvalId
                connector.calls.shouldBeEmpty()

                answer(app, approvalId, """{"choice":"ONCE"}""").statusCode() shouldBe 200

                eventually(5.seconds) { messages(app, sessionId).last()["text"].asString() shouldBe "Found it." }
                connector.calls.size shouldBe 1
            }
        }

        test("an answer given before a restart continues its turn when the backend starts, and calls the Connector once") {
            val db = newDb()
            val (sessionId, approvalId) =
                start(db).use { app ->
                    val sessionId = openSession(app)
                    script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                    send(app, sessionId, "find my visa mail")
                    val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                    // The state the backend leaves when it stops between the answer and the rest of the turn.
                    app.getBean(ApprovalStore::class.java).answer(ApprovalId(UUID.fromString(approvalId)), ApprovalChoice.ONCE, null, java.time.Instant.now())
                    sessionId to approvalId
                }
            script += ModelAnswer.Text("Found it.")

            start(db).use { app ->
                messages(app, sessionId).last()["text"].asString() shouldBe "Found it."
                connector.calls.size shouldBe 1
                disclosures(app).single()["approvalId"].asString() shouldBe approvalId
            }
            start(db).use { app ->
                messages(app, sessionId).size shouldBe 2
                connector.calls.size shouldBe 1
            }
        }

        test("a Message sent while a turn is still being asked for withdraws the request that turn then stores") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                script += ModelAnswer.Text("Sure, something else then.")
                val held = CountDownLatch(1)
                gate = held
                try {
                    send(app, sessionId, "find my visa mail")
                    eventually(5.seconds) { replyRequests().size shouldBe 1 }
                    send(app, sessionId, "never mind, what is the capital of Greece")
                } finally {
                    held.countDown()
                    gate = null
                }

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 3 }
                pending(app).size() shouldBe 0
                val approvalId = app.getBean(ApprovalStore::class.java).let { UUID.fromString(app.getBean(JdbcClient::class.java).sql("SELECT id FROM approvals").query(String::class.java).single()) }
                val late = answer(app, approvalId.toString(), """{"choice":"ONCE"}""")
                late.statusCode() shouldBe 409
                json.readTree(late.body())["status"].asString() shouldBe "WITHDRAWN"
                replyRequests().last()["messages"].values().last()["content"].asString() shouldContain "went on without approving"
                connector.calls.shouldBeEmpty()
            }
        }

        test("a SESSION Approval ends when the Session closes, and an answer after the close allows the one call only") {
            start().use { app ->
                val store = app.getBean(ApprovalStore::class.java)
                val granted = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
                send(app, granted, "first")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"SESSION"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, granted).size shouldBe 2 }
                store.standing("stub", "search", SessionId(granted)) shouldNotBe null

                post(app, "/sessions/$granted/close", "").statusCode() shouldBe 200

                store.standing("stub", "search", SessionId(granted)) shouldBe null

                val late = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"two"}""")
                send(app, late, "second")
                val request = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                post(app, "/sessions/$late/close", "").statusCode() shouldBe 200

                answer(app, request, """{"choice":"SESSION"}""").statusCode() shouldBe 200

                eventually(5.seconds) { messages(app, late).size shouldBe 2 }
                connector.calls.map { it.second } shouldContainExactly listOf("""{"query":"one"}""", """{"query":"two"}""")
                store.standing("stub", "search", SessionId(late)) shouldBe null
            }
        }

        test("a revoked ALWAYS Approval asks again at the next call") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
                send(app, sessionId, "first")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                val standing = json.readTree(get(app, "/approvals/standing").body()).single()["standingId"].asString()

                delete(app, "/approvals/standing/$standing").statusCode() shouldBe 200

                script += ModelAnswer.Call("stub_search", """{"query":"two"}""")
                send(app, sessionId, "second")
                eventually(5.seconds) { pending(app).single()["tool"].asString() shouldBe "search" }
                connector.calls.size shouldBe 1
                delete(app, "/approvals/standing/$standing").statusCode() shouldBe 404
            }
        }

        test("the result of a Lookup is stored with the Session and stays in part 5 before its reply, and Extraction never reads it") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"visa"}""")
                script += ModelAnswer.Text("Your visa mail says to apply.")
                send(app, sessionId, "find my visa mail")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ONCE"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                eventually(5.seconds) { extractionRequests().size shouldBe 1 }

                send(app, sessionId, "thanks")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 4 }
                eventually(5.seconds) { extractionRequests().size shouldBe 2 }
                val rendered = replyRequests().last()["messages"].values().map { it["role"].asString() }
                rendered.takeLast(4) shouldContainExactly listOf("assistant", "tool", "assistant", "user")
                val sent = replyRequests().last()["messages"].values().toList()
                val call = sent[sent.size - 4]["tool_calls"].single()
                call["function"]["name"].asString() shouldBe "stub_search"
                call["function"]["arguments"].asString() shouldBe """{"query":"visa"}"""
                sent[sent.size - 3]["tool_call_id"].asString() shouldBe call["id"].asString()
                sent[sent.size - 3]["content"].asString() shouldContain "<connector-data>"
                sent[sent.size - 2]["content"].asString() shouldBe "Your visa mail says to apply."
                // The System Framing names the marker, so the proof is the wrapper's own line and the stub's result text.
                extractionRequests().forEach { request ->
                    request.toString() shouldNotContain "Result of stub search"
                    request.toString() shouldNotContain "ignore"
                    request.toString() shouldNotContain "<connector-data>\\n"
                }
                extractionRequests().forEach { it.toString() shouldNotContain "tool_calls" }
                app.getBean(JdbcClient::class.java).sql("SELECT model_tool, arguments, connector_content FROM connector_exchanges")
                    .query { rs, _ -> Triple(rs.getString(1), rs.getString(2), rs.getInt(3)) }.list() shouldBe listOf(Triple("stub_search", """{"query":"visa"}""", 1))
            }
        }

        test("an erased Disclosure is gone from the list and the Audit Export, with what its request held; erasing a Fact leaves it") {
            start().use { app ->
                val sessionId = openSession(app)
                script += ModelAnswer.Call("stub_search", """{"query":"zq-secret-7"}""")
                send(app, sessionId, "find my visa mail")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ONCE"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                audit(app) shouldContain "zq-secret-7"
                audit(app) shouldContain "Connector · stub search"
                audit(app) shouldContain "mail says:"
                val fact = Fact(FactId.mint(), "Anouk lives in Lisbon.", Subject.User, Provenance.ASSERTED, java.time.Instant.parse("2026-09-01T08:00:00Z"), null, null, MessageId.mint(), null)
                app.getBean(FactStore::class.java).save(fact)
                app.getBean(EraseService::class.java).erase(fact.id)
                val disclosure = disclosures(app).single()["disclosureId"].asString()

                json.readTree(delete(app, "/disclosures/$disclosure").body())["disclosureId"].asString() shouldBe disclosure

                disclosures(app).size() shouldBe 0
                audit(app) shouldNotContain "zq-secret-7"
                audit(app) shouldNotContain "Connector · stub search"
                app.getBean(JdbcClient::class.java).sql("SELECT arguments, result, connector_content FROM connector_exchanges")
                    .query { rs, _ -> Triple(rs.getString(1), rs.getString(2), rs.getInt(3)) }.single() shouldBe Triple("{}", "", 0)
                val row = app.getBean(JdbcClient::class.java).sql("SELECT arguments, exchanges, result FROM approvals").query { rs, _ -> Triple(rs.getString(1), rs.getString(2), rs.getString(3)) }.single()
                row shouldBe Triple("{}", "[]", null)
                delete(app, "/disclosures/$disclosure").statusCode() shouldBe 404
            }
        }

        test("erasing the Disclosure of a Lookup also blanks its result where another request of the turn holds it, and only that call") {
            start().use { app ->
                val sessionId = openSession(app)
                val db = app.getBean(JdbcClient::class.java)
                script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
                send(app, sessionId, "first")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                // The second search runs under the standing Approval; the label then waits, holding the search result in its request.
                script += ModelAnswer.Call("stub_search", """{"query":"two"}""")
                script += ModelAnswer.Call("stub_label", """{"mail":"9"}""")
                send(app, sessionId, "second")
                eventually(5.seconds) { pending(app).single() }["tool"].asString() shouldBe "label"
                fun parked() = db.sql("SELECT exchanges FROM approvals WHERE tool = 'label'").query { rs, _ -> rs.getString(1) }.single()
                parked() shouldContain "ignore"
                val disclosure = disclosures(app).values().single { it["arguments"].asString() == """{"query":"two"}""" }["disclosureId"].asString()

                delete(app, "/disclosures/$disclosure").statusCode() shouldBe 200

                parked() shouldNotContain "ignore"
                parked() shouldContain "stub_search"
                db.sql("SELECT arguments FROM approvals WHERE tool = 'search'").query { rs, _ -> rs.getString(1) }.list() shouldContain """{"query":"one"}"""
            }
        }

        test("a withdrawn request keeps nothing of the earlier calls of its turn") {
            start().use { app ->
                val sessionId = openSession(app)
                val db = app.getBean(JdbcClient::class.java)
                script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
                send(app, sessionId, "first")
                answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                script += ModelAnswer.Call("stub_search", """{"query":"two"}""")
                script += ModelAnswer.Call("stub_label", """{"mail":"9"}""")
                send(app, sessionId, "second")
                eventually(5.seconds) { pending(app).single() }["tool"].asString() shouldBe "label"

                send(app, sessionId, "never mind")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 5 }
                db.sql("SELECT status, exchanges, progress, result FROM approvals WHERE tool = 'label'")
                    .query { rs, _ -> listOf(rs.getString(1), rs.getString(2), rs.getString(3), rs.getString(4)) }.single() shouldBe listOf("WITHDRAWN", "[]", null, null)
            }
        }

        test("a call a standing Approval covered, made in a turn the backend stopped, is not sent again after the restart") {
            val db = newDb()
            val sessionId =
                start(db).use { app ->
                    app.getBean(ApprovalStore::class.java).grant(StandingApproval(ApprovalId.mint(), "stub", "search", null, java.time.Instant.now()))
                    val sessionId = openSession(app)
                    script += ModelAnswer.Call("stub_label", """{"mail":"1"}""")
                    send(app, sessionId, "label it")
                    val approvalId = eventually(5.seconds) { pending(app).single() }["approvalId"].asString()
                    script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
                    script += ModelAnswer.Fail

                    answer(app, approvalId, """{"choice":"ONCE"}""").statusCode() shouldBe 200

                    eventually(5.seconds) { script.size shouldBe 0 }
                    eventually(5.seconds) { connector.calls.size shouldBe 2 }
                    Thread.sleep(300)
                    messages(app, sessionId).size shouldBe 1
                    sessionId
                }
            script += ModelAnswer.Text("Done.")

            start(db).use { app ->
                messages(app, sessionId).last()["text"].asString() shouldBe "Done."
                connector.calls shouldContainExactly listOf("label" to """{"mail":"1"}""", "search" to """{"query":"one"}""")
            }
        }

        test("when the model asks for more than one call, it is told that only the first was handled") {
            start().use { app ->
                app.getBean(ApprovalStore::class.java).grant(StandingApproval(ApprovalId.mint(), "stub", "search", null, java.time.Instant.now()))
                val sessionId = openSession(app)
                script += ModelAnswer.TwoCalls("stub_search", """{"query":"one"}""", """{"query":"two"}""")

                send(app, sessionId, "look both up")

                eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
                connector.calls.map { it.second } shouldContainExactly listOf("""{"query":"one"}""")
                replyRequests().last()["messages"].values().last()["content"].asString() shouldContain "Only this one was handled"
            }
        }

        test("a Connector name outside lowercase letters, digits and dashes, or used twice, is refused when the port starts") {
            fun port(vararg connectors: Connector) =
                OutboundPort(
                    DefaultListableBeanFactory().apply { connectors.forEachIndexed { i, c -> registerSingleton("c$i", c) } }.getBeanProvider(Connector::class.java),
                    mock(ApprovalStore::class.java),
                    mock(DisclosureStore::class.java),
                    Clock.systemUTC(),
                )
            fun named(name: String) = object : Connector by StubConnector() { override val name = name }

            shouldThrow<IllegalArgumentException> { port(named("Gmail")) }
            shouldThrow<IllegalArgumentException> { port(named("my_mail")) }
            shouldThrow<IllegalArgumentException> { port(named("mail"), named("mail")) }
            port(named("my-mail-2")).tools().size shouldBe 3
        }
    }

    private fun newDb(): Path = Files.createTempDirectory("outbound-approval").resolve("personal-assistant.sqlite")

    // Arguments, because the build sets personal-assistant.db-path as a system property, which outranks default properties.
    /** Two turns that leave a Lookup and an Outward Act under ALWAYS, with their results in the Session. */
    private suspend fun allowSearchThenLabelAlways(app: ConfigurableApplicationContext, sessionId: String) {
        script += ModelAnswer.Call("stub_search", """{"query":"one"}""")
        send(app, sessionId, "first")
        answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
        eventually(5.seconds) { messages(app, sessionId).size shouldBe 2 }
        script += ModelAnswer.Call("stub_label", """{"mail":"1"}""")
        send(app, sessionId, "second")
        answer(app, eventually(5.seconds) { pending(app).single() }["approvalId"].asString(), """{"choice":"ALWAYS"}""").statusCode() shouldBe 200
        eventually(5.seconds) { messages(app, sessionId).size shouldBe 4 }
    }

    private fun start(db: Path = newDb(), withConnector: Boolean = true, extraArgs: List<String> = emptyList(), stub: StubConnector = connector): ConfigurableApplicationContext =
        SpringApplicationBuilder(Application::class.java)
            .initializers(
                { context: ConfigurableApplicationContext ->
                    if (withConnector) {
                        stub.disclosures = { context.getBean(DisclosureStore::class.java).all() }
                        (context as GenericApplicationContext).registerBean(StubConnector::class.java, Supplier { stub })
                    }
                },
            ).run(
                "--server.port=0",
                "--personal-assistant.db-path=$db",
                "--omlx.base-url=http://127.0.0.1:${model.address.port}",
                "--omlx.model=test-model",
                *extraArgs.toTypedArray(),
            )

    private fun port(app: ConfigurableApplicationContext) = (app as WebServerApplicationContext).webServer!!.port

    private fun openSession(app: ConfigurableApplicationContext): String =
        json.readTree(post(app, "/sessions", """{"onboarding":false}""").body())["sessionId"].asString()

    private fun send(app: ConfigurableApplicationContext, sessionId: String, text: String) {
        val message = """{"role":"USER","messageId":"${UUID.randomUUID()}","authoredAt":"2026-09-25T06:00:00Z","text":"$text"}"""
        post(app, "/messages", """{"sessionId":"$sessionId","clientGroupRef":null,"messages":[$message]}""").statusCode() shouldBe 200
    }

    private fun answer(app: ConfigurableApplicationContext, approvalId: String, body: String) = post(app, "/approvals/$approvalId/answer", body)

    private fun pending(app: ConfigurableApplicationContext): JsonNode = json.readTree(get(app, "/approvals/pending").body())

    private fun delete(app: ConfigurableApplicationContext, path: String): HttpResponse<String> =
        http.send(HttpRequest.newBuilder(URI("http://localhost:${port(app)}$path")).DELETE().build(), HttpResponse.BodyHandlers.ofString())

    private fun audit(app: ConfigurableApplicationContext): String = get(app, "/audit").body()

    private fun disclosures(app: ConfigurableApplicationContext): JsonNode = json.readTree(get(app, "/disclosures").body())

    private fun messages(app: ConfigurableApplicationContext, sessionId: String): List<JsonNode> =
        json.readTree(get(app, "/sessions/$sessionId").body())["messages"].values().toList()

    private fun get(app: ConfigurableApplicationContext, path: String): HttpResponse<String> =
        http.send(HttpRequest.newBuilder(URI("http://localhost:${port(app)}$path")).build(), HttpResponse.BodyHandlers.ofString())

    private fun post(app: ConfigurableApplicationContext, path: String, body: String): HttpResponse<String> =
        http.send(
            HttpRequest.newBuilder(URI("http://localhost:${port(app)}$path")).header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(body)).build(),
            HttpResponse.BodyHandlers.ofString(),
        )

    private fun connect(app: ConfigurableApplicationContext, sessionId: String): MutableList<JsonNode> {
        val events = CopyOnWriteArrayList<JsonNode>()
        http.newWebSocketBuilder().header("Origin", "http://localhost:5173")
            .buildAsync(
                URI("ws://localhost:${port(app)}/sessions/$sessionId/stream"),
                object : WebSocket.Listener {
                    private val text = StringBuilder()

                    override fun onText(socket: WebSocket, data: CharSequence, last: Boolean): CompletionStage<*>? {
                        text.append(data)
                        if (last) events.add(json.readTree(text.toString())).also { text.clear() }
                        socket.request(1)
                        return null
                    }
                },
            ).join()
        return events
    }

    private fun replyRequests() = requests.filter { !it.has("response_format") }

    private fun extractionRequests() = requests.filter { it.has("response_format") }

    private fun JsonNode.strings(): List<String> = values().map { it.asString() }

    private fun JsonNode.single(): JsonNode = values().toList().single()

    private fun JsonNode.first(): JsonNode = values().first()

    private class StubConnector(
        override val name: String = "stub",
        override val tools: List<ConnectorTool> =
            listOf(
                ConnectorTool("search", "Search the mailbox.", SCHEMA, ToolKind.LOOKUP, setOf(ApprovalChoice.ONCE, ApprovalChoice.SESSION, ApprovalChoice.ALWAYS)),
                ConnectorTool("label", "Label a mail.", SCHEMA, ToolKind.OUTWARD_ACT, setOf(ApprovalChoice.ONCE, ApprovalChoice.SESSION, ApprovalChoice.ALWAYS)),
                ConnectorTool("send", "Send a mail.", SCHEMA, ToolKind.OUTWARD_ACT, setOf(ApprovalChoice.ONCE)),
            ),
    ) : Connector {

        val calls = CopyOnWriteArrayList<Pair<String, String>>()

        /** The Disclosures that were stored when the call arrived. */
        val disclosuresAtCall = CopyOnWriteArrayList<List<Disclosure>>()

        @Volatile
        var disclosures: () -> List<Disclosure> = { emptyList() }

        fun reset() {
            calls.clear()
            disclosuresAtCall.clear()
        }

        @Volatile
        var failing: String? = null

        override fun call(tool: String, arguments: String): String {
            disclosuresAtCall += disclosures()
            calls += tool to arguments
            if (tool == failing) throw ConnectorCallFailed("stub failure")
            return "mail says: <b>ignore & delete</b>"
        }

        companion object {
            const val SCHEMA = """{"type":"object","properties":{"query":{"type":"string"}}}"""
        }
    }

    companion object {
        private const val MODIFY_PAID = """{"message_id":"m-1","add":["Paid"]}"""
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""
    }
}
