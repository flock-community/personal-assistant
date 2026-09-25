package community.flock.personalassistant.eval

import community.flock.personalassistant.Application
import community.flock.personalassistant.adapter.outbound.persistence.SqliteFactStore
import community.flock.personalassistant.adapter.outbound.persistence.SqliteSessionRepository
import community.flock.personalassistant.application.port.outbound.FactStore
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.context.TokenCounter
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import org.springframework.beans.factory.config.BeanPostProcessor
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import org.springframework.jdbc.core.simple.JdbcClient
import org.sqlite.SQLiteDataSource
import java.io.File
import java.time.Clock
import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.util.UUID

/** Token counts of the reply prompt, by part. Part 4 is counted from the lines that show a recalled Fact. */
private data class PromptSize(
    val system: Int,
    val part4: Int,
    val part4Shown: Int,
    val part5Turns: Int,
    val part5: Int,
    val dropped: Int,
    val part6: Int,
    val current: Int,
)

/** One reply and what it saw and wrote. [prompt] and [sessionState] are null for the recorded Session, which kept neither. */
private data class Turn(
    val reply: String,
    val recalled: List<Fact>,
    val prompt: PromptSize?,
    val sessionState: String?,
    val extracted: List<Fact>,
    val superseded: List<Fact>,
)

/** A batch of the recorded Session and the reply that answered it. */
private data class Batch(val messages: List<UserMessage>, val reply: AssistantMessage)

/**
 * PER-29 prototype, throwaway. Replays the user's Messages of a recorded Session against a copy of the store as it was
 * before that Session, once per [Variant], through the real Recall, reply and Extraction, and writes the replies and what
 * each prompt held beside the recorded ones to build/replay/<session>/report.md. The report is rewritten after every turn.
 *
 * The replayed Messages answer the recorded replies, not the replayed ones, so a variant's reply can drift from what the
 * next Message responds to. The report and the store copies are Personal Data and stay under build/ on this machine.
 *
 * Run with `./gradlew replay -Preplay.snapshot=<store copied before the Session>`; see the task for the other properties.
 */
class SessionReplay : FunSpec() {
    init {
        // A replay takes hours of blocking model calls; the default timeout fails a complete run after it returns.
        test("session replay").config(timeout = kotlin.time.Duration.INFINITE, invocationTimeout = kotlin.time.Duration.INFINITE) {
            val recordedDb = File(System.getProperty("replay.recorded"))
            val snapshot = File(checkNotNull(System.getProperty("replay.snapshot")?.takeIf { it.isNotBlank() }) { "set -Preplay.snapshot" })
            val variants = Variant.parse(System.getProperty("replay.variants"))
            check(recordedDb.isFile) { "no recorded store at $recordedDb" }
            check(snapshot.isFile) { "no snapshot at $snapshot" }

            val recorded = Recorded(recordedDb)
            val session = recorded.session(System.getProperty("replay.session")?.takeIf { it.isNotBlank() }?.let(::SessionId))
            val batches = batches(session)
            val dir = File("build/replay/${session.id.value}").apply { mkdirs() }
            val report = File(dir, "report.md")
            val turns = linkedMapOf("recorded" to batches.map(recorded::turn))

            fun write() = report.writeText(render(session, snapshot, batches, turns))
            write()
            for (variant in variants) {
                val results = mutableListOf<Turn>()
                turns[variant.key] = results
                replay(session, batches, variant, copy(snapshot, File(dir, "${variant.key}.sqlite"))) { results += it; write() }
            }
            println("Replay report: ${report.absolutePath}")
        }
    }

    /** The recorded store, read without starting the backend on it: a start would run its pending Extractions. */
    private class Recorded(file: File) {
        private val jdbcClient = JdbcClient.create(SQLiteDataSource().apply { url = "jdbc:sqlite:${file.absolutePath}?open_mode=1" })
        private val sessions = SqliteSessionRepository(jdbcClient)
        private val facts = SqliteFactStore(jdbcClient)
        private val all by lazy { allFacts(jdbcClient, facts) }

        /** The Session with [id], or the one opened last that has a reply. */
        fun session(id: SessionId?): Session =
            if (id != null) {
                checkNotNull(sessions.find(id)) { "no Session ${id.value} in the recorded store" }
            } else {
                sessions.all().filter { s -> s.messages.any { it is AssistantMessage && it.answers.isNotEmpty() } }.maxByOrNull { it.openedAt }
                    ?: error("the recorded store has no Session with a reply")
            }

        fun turn(batch: Batch) =
            Turn(
                reply = batch.reply.text,
                recalled = batch.reply.recalled.mapNotNull(facts::findById),
                prompt = null,
                sessionState = null,
                extracted = facts.findByMessages(batch.messages.map { it.id }),
                superseded = all.filter { it.validTo == batch.messages.maxOf { m -> m.authoredAt } },
            )
    }

    /** Wraps the model to keep each reply prompt, and fixes the clock at the recorded reply's time so the System Framing shows it. */
    private class Recorder : BeanPostProcessor {
        var now: Instant = Instant.EPOCH
        var lastReply: Context? = null

        private val clock =
            object : Clock() {
                override fun instant() = now

                override fun getZone(): ZoneId = ZoneOffset.UTC

                override fun withZone(zone: ZoneId) = this
            }

        override fun postProcessAfterInitialization(bean: Any, beanName: String): Any =
            when (bean) {
                is ModelGateway ->
                    object : ModelGateway by bean {
                        override fun reply(context: Context): String {
                            lastReply = context
                            return bean.reply(context)
                        }
                    }
                is Clock -> clock
                else -> bean
            }
    }

    private fun replay(session: Session, batches: List<Batch>, variant: Variant, db: File, onTurn: (Turn) -> Unit) {
        val recorder = Recorder()
        val args = listOf("--server.port=0", "--personal-assistant.db-path=${db.absolutePath}") + variant.args
        SpringApplicationBuilder(Application::class.java)
            .initializers({ context: ConfigurableApplicationContext -> context.beanFactory.addBeanPostProcessor(recorder) })
            .run(*args.toTypedArray())
            .use { app ->
                val sessions = app.getBean(SessionRepository::class.java)
                val facts = app.getBean(FactStore::class.java)
                val jdbcClient = app.getBean(JdbcClient::class.java)
                val tokens = app.getBean(TokenCounter::class.java)
                val service = app.getBean(ReplyService::class.java)

                // New ids: a snapshot copied after the Session opened already holds its first Messages.
                val id = sessions.open(Session(SessionId.mint(), session.openedAt, null, emptyList()))
                (session.messages.firstOrNull() as? AssistantMessage)?.takeIf { session.isOnboarding }
                    ?.let { sessions.append(id, listOf(it.copy(id = MessageId.mint()))) }

                for (batch in batches) {
                    val history = checkNotNull(sessions.find(id)).messages
                    val messages = sessions.append(id, batch.messages.map { it.copy(id = MessageId.mint()) })
                    recorder.now = batch.reply.authoredAt
                    recorder.lastReply = null
                    // A reply the model does not give, such as a prompt the engine refused for lack of memory, is recorded and the replay goes on.
                    val error =
                        try {
                            service.replyNow(id, messages)
                            null
                        } catch (e: RuntimeException) {
                            e.javaClass.simpleName
                        }

                    val reply = if (error == null) checkNotNull(sessions.find(id)).messages.last() as AssistantMessage else null
                    val context = recorder.lastReply
                    val recalled = reply?.recalled.orEmpty().mapNotNull(facts::findById)
                    val batchIds = messages.map { it.id }.toSet()
                    val (current, part5) = context?.messages.orEmpty().partition { it.id in batchIds }
                    val state = current.firstOrNull()?.text?.takeIf { it.startsWith("Session state:") }?.substringBefore("\n\n")
                    val part4Lines = context?.system.orEmpty().lines().filter { line -> recalled.any { line.endsWith(" · ${it.statement}") } }
                    val closedAt = messages.maxOf { it.authoredAt }
                    onTurn(
                        Turn(
                            reply = reply?.text ?: "(no reply: $error)",
                            recalled = recalled,
                            prompt =
                                context?.let {
                                    PromptSize(
                                        system = tokens.count(it.system),
                                        part4 = part4Lines.sumOf(tokens::count),
                                        part4Shown = part4Lines.size,
                                        part5Turns = part5.size,
                                        part5 = part5.sumOf { message -> tokens.count(message.text) },
                                        dropped = history.size - part5.size,
                                        part6 = state?.let(tokens::count) ?: 0,
                                        current = current.sumOf { message -> tokens.count(message.text) } - (state?.let(tokens::count) ?: 0),
                                    )
                                },
                            sessionState = state,
                            extracted = facts.findByMessages(batchIds),
                            superseded = allFacts(jdbcClient, facts).filter { it.validTo == closedAt },
                        ),
                    )
                }
            }
    }

    private fun batches(session: Session): List<Batch> {
        val users = session.messages.filterIsInstance<UserMessage>().associateBy { it.id }
        return session.messages.filterIsInstance<AssistantMessage>()
            .filter { it.answers.isNotEmpty() }
            .map { reply -> Batch(reply.answers.mapNotNull(users::get), reply) }
    }

    private fun copy(snapshot: File, target: File): File {
        listOf("", "-journal", "-wal", "-shm").forEach { File(target.path + it).delete() }
        return snapshot.copyTo(target)
    }

    private fun render(session: Session, snapshot: File, batches: List<Batch>, turns: Map<String, List<Turn>>) =
        buildString {
            append("# Session replay\n\n")
            append("Session `${session.id.value}`, opened ${TIME.format(session.openedAt)}, ${batches.size} turns. ")
            append("Snapshot `${snapshot.absolutePath}`. Written ${TIME.format(Instant.now())}.\n\n")
            append("Replayed Messages answer the recorded replies, not the replayed ones. Token counts are the backend's estimate.\n\n")

            val replayed = turns.filterKeys { it != "recorded" }
            if (replayed.isNotEmpty()) {
                append("| Turn | ${replayed.keys.joinToString(" | ") { "$it: recalled / shown · part 5 turns · dropped · prompt tokens" }} |\n")
                append("|---|${replayed.keys.joinToString("") { "---|" }}\n")
                batches.indices.forEach { index ->
                    append("| ${index + 1} | ")
                    append(
                        replayed.values.joinToString(" | ") { list ->
                            list.getOrNull(index)?.let { turn ->
                                turn.prompt?.let { p -> "${turn.recalled.size} / ${p.part4Shown} · ${p.part5Turns} · ${p.dropped} · ${p.system + p.part5 + p.part6 + p.current}" }
                                    ?: turn.reply
                            } ?: ""
                        },
                    )
                    append(" |\n")
                }
                append("\n")
            }

            batches.forEachIndexed { index, batch ->
                append("## Turn ${index + 1} · ${TIME.format(batch.reply.authoredAt)}\n\n")
                append(batch.messages.joinToString("\n>\n") { quote(it.text) }).append("\n\n")
                for ((name, list) in turns) {
                    val turn = list.getOrNull(index) ?: continue
                    append("### $name\n\n${turn.reply}\n\n")
                    turn.prompt?.let {
                        append(
                            "- Prompt: parts 1–4 ${it.system} tokens, of which part 4 ${it.part4} · part 5 ${it.part5Turns} turns, " +
                                "${it.part5} tokens, ${it.dropped} dropped · part 6 ${it.part6} tokens · current input ${it.current} tokens\n",
                        )
                    }
                    turn.sessionState?.let { append("- Part 6:\n\n").append(it.lines().joinToString("\n") { line -> "      $line" }).append("\n\n") }
                    facts("Recalled", turn.recalled)
                    facts("Extracted", turn.extracted)
                    facts("Superseded", turn.superseded)
                    append("\n")
                }
            }
        }

    private fun StringBuilder.facts(label: String, facts: List<Fact>) {
        append("- $label: ${facts.size}\n")
        facts.forEach { append("  - ${DAY.format(it.validFrom)} · ${it.provenance.name.lowercase()} · ${it.statement}${if (it.validTo != null) " (closed ${TIME.format(it.validTo)})" else ""}\n") }
    }

    private fun quote(text: String) = text.lines().joinToString("\n") { "> $it" }

    companion object {
        private val DAY = DateTimeFormatter.ISO_LOCAL_DATE.withZone(ZoneOffset.UTC)
        private val TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm 'UTC'").withZone(ZoneOffset.UTC)

        private fun allFacts(jdbcClient: JdbcClient, facts: FactStore): List<Fact> =
            jdbcClient.sql("SELECT id FROM facts").query(String::class.java).list().mapNotNull { facts.findById(FactId(UUID.fromString(it))) }
    }
}
