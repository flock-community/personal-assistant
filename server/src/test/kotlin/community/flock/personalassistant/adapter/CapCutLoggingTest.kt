package community.flock.personalassistant.adapter

import ch.qos.logback.classic.Logger
import ch.qos.logback.classic.spi.ILoggingEvent
import ch.qos.logback.core.read.ListAppender
import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContain
import io.kotest.matchers.string.shouldContain
import org.slf4j.LoggerFactory
import org.springframework.boot.builder.SpringApplicationBuilder
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.nio.file.Files
import java.time.Instant
import java.util.concurrent.CopyOnWriteArrayList

/** ContextAssembler.capCuts and its use in ReplyService: a count is logged when a cap cuts, never the Fact or line it drops. */
class CapCutLoggingTest : FunSpec() {
    private val json = JsonMapper.builder().build()

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/v1/chat/completions") { exchange ->
                val body = json.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to NO_FACTS)))))
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }

    init {
        afterSpec { model.stop(0) }

        test("a Backstory cap cut logs how many Facts it drops, and no others") {
            val logged = replyWithLogging("--context.backstory=0", backstoryFacts = 2)

            logged shouldContain "context cap cut session=CAP_CUT_SESSION preferences=0 backstory=2 thread=0 recalled=0 sessionState=0"
        }

        test("no cap cut logs nothing") {
            val logged = replyWithLogging(backstoryFacts = 1)

            logged.filter { it.contains("context cap cut") }.shouldBeEmpty()
        }

        test("a turn window drop logs how many turns left part 5") {
            // 16 history turns of 858 tokens each (production budget): the oldest 8 (a dropBlock) no longer fit
            // the ~8,998-token part 5 window, so turnWindow drops them and keeps the newest 8 (the minTurns floor).
            val logged = replyWithLogging(backstoryFacts = 0, history = List(16) { "word ".repeat(600) })

            logged.single { it.startsWith("contacting model") } shouldContain "droppedTurns=8"
        }

        test("no turn window drop logs droppedTurns=0") {
            val logged = replyWithLogging(backstoryFacts = 0)

            logged.single { it.startsWith("contacting model") } shouldContain "droppedTurns=0"
        }
    }

    /**
     * Runs one reply against a fresh store with [backstoryFacts] short Backstory Facts and [history] earlier user
     * turns, and returns the ReplyService debug lines logged during it, with the Session id replaced by a fixed
     * placeholder.
     */
    private fun replyWithLogging(vararg args: String, backstoryFacts: Int, history: List<String> = emptyList()): List<String> {
        val db = Files.createTempDirectory("cap-cut-logging").resolve("personal-assistant.sqlite")
        SpringApplicationBuilder(Application::class.java).run(
            "--server.port=0",
            "--personal-assistant.db-path=$db",
            "--omlx.base-url=http://127.0.0.1:${model.address.port}",
            "--omlx.model=test-model",
            *args,
        ).use { app ->
            repeat(backstoryFacts) { index ->
                app.getBean(FactStore::class.java).save(
                    Fact(
                        FactId.mint(),
                        "Backstory fact $index.",
                        Subject.User,
                        Provenance.ASSERTED,
                        Instant.parse("2026-08-0${index + 1}T08:00:00Z"),
                        null,
                        null,
                        MessageId.mint(),
                        null,
                        part = ModelPart.BACKSTORY,
                    ),
                )
            }
            val sessions = app.getBean(SessionRepository::class.java)
            val sessionId = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-20T08:00:00Z"), null, emptyList()))
            history.forEachIndexed { index, text ->
                sessions.append(sessionId, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:00Z").plusSeconds(index.toLong()), text)))
            }
            val batch = sessions.append(sessionId, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T09:00:00Z"), "Hello")))

            val logged = ListAppender<ILoggingEvent>().apply { start() }
            (LoggerFactory.getLogger(ReplyService::class.java) as Logger).addAppender(logged)

            app.getBean(ReplyService::class.java).replyNow(sessionId, batch)

            return logged.list.map { it.formattedMessage.replace(sessionId.value.toString(), "CAP_CUT_SESSION") }
        }
    }

    companion object {
        private const val NO_FACTS = """{"thread":"","intent":"","statements":[],"supersedes":[],"corrects":[]}"""
    }
}
