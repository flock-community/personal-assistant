package community.flock.personalassistant.adapter

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.NotebookFolder
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.port.outbound.ThreadStore
import community.flock.personalassistant.application.service.EraseService
import community.flock.personalassistant.application.service.NotebookService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.assertions.nondeterministic.eventually
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.paths.shouldExist
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import tools.jackson.databind.json.JsonMapper
import java.net.InetSocketAddress
import java.nio.file.Files
import java.nio.file.Path
import java.time.Instant
import kotlin.io.path.readText
import kotlin.io.path.writeText
import kotlin.time.Duration.Companion.seconds

/** The backend renders the Notebook into the configured folder after each change, and an erased Fact leaves it (ADR 0023). */
class NotebookExportTest : FunSpec() {
    private val json = JsonMapper.builder().build()

    private val model =
        HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/") { exchange ->
                val request = json.readTree(exchange.requestBody)
                val content = if (request.has("response_format")) EXTRACTION else "Stub reply."
                val body = json.writeValueAsBytes(mapOf("choices" to listOf(mapOf("message" to mapOf("role" to "assistant", "content" to content)))))
                exchange.responseHeaders.add("Content-Type", "application/json")
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }

    init {
        afterSpec { model.stop(0) }

        test("the folder holds the Notebook at start, follows a closed Session, and loses an erased Fact before Erase returns") {
            val vault = Files.createTempDirectory("vault")
            vault.resolve("Ideas.md").writeText("# My own note\n")
            start(newDb(), vault).use { app ->
                val work = Thread(ThreadId.mint(), "Work").also(app.getBean(ThreadStore::class.java)::save)
                val session = session(app, work, "My manager is Pieter. I work at Acme.")
                val message = session.messages.single().id
                val erased = fact(app, "My manager is Pieter.", work, message)
                fact(app, "I work at Acme.", work, message)

                app.getBean(SessionService::class.java).close(session.id)

                val page = vault.resolve("Threads/Work.md")
                eventually(5.seconds) { page.readText() shouldContain erased.statement }
                vault.resolve("Notebook.md").shouldExist()
                vault.resolve("Session log/Session log 2026-09-20.md").readText() shouldContain "[[Threads/Work|Work]]"

                app.getBean(EraseService::class.java).erase(erased.id)

                page.readText() shouldNotContain erased.statement
                page.readText() shouldContain "I work at Acme."
                Files.walk(vault).use { paths -> paths.filter(Files::isRegularFile).toList() }.forEach { it.readText() shouldNotContain erased.statement }
                vault.resolve("Ideas.md").readText() shouldBe "# My own note\n"
            }
        }

        test("an Extraction that writes a Fact renders it into the folder") {
            val vault = Files.createTempDirectory("vault")
            start(newDb(), vault).use { app ->
                app.getBean(SessionService::class.java).send(SendMessagesCommand(null, null, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T08:00:00Z"), "I visit Anouk in May"))))

                eventually(5.seconds) { vault.resolve("Threads/Family.md").readText() shouldContain "- 2026-09-20: I visit Anouk in May." }
                vault.resolve("Session log/Session log 2026-09-20.md").readText() shouldContain "I visit Anouk in May."
            }
        }

        test("without a path the backend has no folder to write, and an export does nothing") {
            start(newDb(), null).use { app ->
                app.getBeanProvider(NotebookFolder::class.java).ifAvailable.shouldBeNull()
                app.getBean(NotebookService::class.java).export()
            }
        }
    }

    private fun session(app: ConfigurableApplicationContext, thread: Thread, text: String): Session {
        val sessions = app.getBean(SessionRepository::class.java)
        val id = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-20T07:00:00Z"), null, emptyList()))
        sessions.append(id, listOf(UserMessage(MessageId.mint(), Instant.parse("2026-09-20T07:01:00Z"), text)))
        return checkNotNull(sessions.update(id) { it.copy(threadId = thread.id) })
    }

    private fun fact(app: ConfigurableApplicationContext, statement: String, thread: Thread, message: MessageId) =
        Fact(FactId.mint(), statement, Subject.User, Provenance.ASSERTED, Instant.parse("2026-09-20T07:01:00Z"), null, thread.id, message, null)
            .also(app.getBean(FactStore::class.java)::save)

    private fun newDb(): Path = Files.createTempDirectory("notebook-export").resolve("personal-assistant.sqlite")

    // Arguments, because the build sets personal-assistant.db-path as a system property, which outranks default properties.
    private fun start(db: Path, vault: Path?): ConfigurableApplicationContext =
        SpringApplicationBuilder(Application::class.java).run(
            "--server.port=0",
            "--personal-assistant.db-path=$db",
            "--omlx.base-url=http://127.0.0.1:${model.address.port}",
            "--omlx.model=test-model",
            "--notebook.export.path=${vault ?: ""}",
        )

    private companion object {
        const val EXTRACTION = """{"thread":"Family","intent":"Plan the visit","statements":[{"message":0,"text":"I visit Anouk in May."}],"supersedes":[],"corrects":[]}"""
    }
}
