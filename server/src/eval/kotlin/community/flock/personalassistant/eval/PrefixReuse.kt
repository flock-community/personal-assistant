package community.flock.personalassistant.eval

import community.flock.personalassistant.Application
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelSwitch
import community.flock.personalassistant.application.port.outbound.ServedModels
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.application.service.ConsolidationService
import community.flock.personalassistant.application.service.ReplyService
import community.flock.personalassistant.application.service.SessionService
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.context.TokenCounter
import community.flock.personalassistant.domain.extraction.ExtractedStatement
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.notebook.PagePrompt
import io.kotest.core.spec.style.FunSpec
import org.springframework.beans.factory.config.BeanPostProcessor
import org.springframework.boot.builder.SpringApplicationBuilder
import org.springframework.context.ConfigurableApplicationContext
import tools.jackson.databind.json.JsonMapper
import tools.jackson.module.kotlin.kotlinModule
import tools.jackson.module.kotlin.readValue
import java.io.File
import java.nio.file.Files
import java.time.Duration
import java.time.Instant

/** Where turn N's prompt first differs from turn N-1's prompt and reply. */
private enum class Break(val label: String) {
    PART_1("1"),
    PART_2("2"),
    PART_3("3"),
    PART_4("4"),
    PART_5("5"),
    PREVIOUS_BATCH("5, previous batch"),
    CURRENT("current Message"),
}

private data class TurnReuse(val promptTokens: Int, val reusedTokens: Int, val breaksAt: Break?)

/**
 * PER-66: how much of each reply prompt an engine with a prefix cache could reuse from the turn before, without a model.
 * Runs the Sessions of sparring-cases.json through the real Recall, Context Assembly and Extraction, with a stub model:
 * the reply is a fixed text, and Extraction stores each user Message as one asserted Statement on one Thread. Recall
 * uses the keyword search only, because the stub has no embeddings.
 *
 * For each turn after the first it compares the prompt, rendered in the ChatML template, with the previous prompt followed
 * by its reply, and reports the prompt tokens, the tokens of the common prefix, and the part of the prompt where the
 * first difference falls. "5, previous batch" is the first Message of the previous batch: in its own turn it carried the
 * time line and part 6, which part 5 of the next turn leaves out. Token counts are the backend's estimate.
 *
 * Writes build/reports/eval/prefix-reuse.md. Run with `./gradlew prefixReuse`.
 */
class PrefixReuse : FunSpec() {
    init {
        test("prefix reuse") {
            val variants = Variant.parse(System.getProperty("prefix-reuse.variants", "full,no-recall"))
            val cases =
                JsonMapper.builder().addModule(kotlinModule()).build()
                    .readValue<List<SparringCase>>(checkNotNull(javaClass.classLoader.getResourceAsStream("sparring-cases.json")))

            val report =
                buildString {
                    append("# Prefix reuse\n\n")
                    append("Reply prompts of synthetic Sessions (sparring-cases.json), stub model, keyword Recall only. ")
                    append("Tokens are the backend's estimate of 3.5 characters per token. A turn reuses the common prefix of its prompt ")
                    append("with the previous prompt and reply, in the ChatML template.\n")
                    for (variant in variants) {
                        for (case in cases) {
                            val (earlier, later) = run(case, variant)
                            session("${variant.key} · ${case.name} · earlier Session", earlier)
                            session("${variant.key} · ${case.name} · later Session", later)
                        }
                    }
                }
            println(report)
            File("build/reports/eval/prefix-reuse.md").apply { parentFile.mkdirs() }.writeText(report)
        }
    }

    private fun StringBuilder.session(title: String, turns: List<TurnReuse>) {
        val compared = turns.drop(1)
        val prompt = compared.sumOf { it.promptTokens }
        val reused = compared.sumOf { it.reusedTokens }
        append("\n## $title\n\n")
        append("${compared.size} turns after the first. Prompt tokens processed again: ${prompt - reused} of $prompt (${percent(prompt - reused, prompt)}).\n\n")
        append("| Breaks at | Turns |\n|---|---|\n")
        compared.groupingBy { it.breaksAt }.eachCount().toSortedMap(compareBy { it?.ordinal ?: -1 }).forEach { (part, count) ->
            append("| ${part?.label ?: "-"} | $count |\n")
        }
        append("\n| Turn | Prompt tokens | Reused | Processed again | Breaks at |\n|---|---|---|---|---|\n")
        turns.forEachIndexed { index, turn ->
            append("| ${index + 1} | ${turn.promptTokens} | ${turn.reusedTokens} | ${turn.promptTokens - turn.reusedTokens} | ${turn.breaksAt?.label ?: "-"} |\n")
        }
    }

    private fun percent(part: Int, whole: Int) = if (whole == 0) "-" else "%.0f%%".format(100.0 * part / whole)

    /** Keeps each reply prompt, in order. */
    private class StubModel : ModelGateway, BeanPostProcessor {
        val prompts = mutableListOf<Context>()

        override fun postProcessAfterInitialization(bean: Any, beanName: String): Any = if (bean is ModelGateway) this else bean

        override fun reply(context: Context): String {
            prompts += context
            return REPLY
        }

        override fun extract(prompt: ExtractionPrompt): ExtractionReply {
            val messages = prompt.instruction.substringAfter("\nMessages:\n").substringBefore("\n\nExisting threads:").lines()
            val statements =
                messages.mapNotNull { MESSAGE.matchEntire(it) }.map { match -> ExtractedStatement(match.groupValues[1].toInt(), match.groupValues[2]) }
            return ExtractionReply(THREAD, INTENT, statements, emptyList(), emptyList(), language = "English")
        }

        override fun summarize(prompt: ThreadSummaryPrompt) = SUMMARY

        override fun writePage(prompt: PagePrompt): String = throw UnsupportedOperationException()

        override fun embedStatements(statements: List<String>): List<FloatArray> = throw UnsupportedOperationException("no embedding model")

        override fun embedQuery(query: String): FloatArray = throw UnsupportedOperationException("no embedding model")

        override fun models(): ServedModels = throw UnsupportedOperationException("no model server")

        override fun switchModel(name: String): ModelSwitch = throw UnsupportedOperationException("no model server")
    }

    /** The prefix reuse of each turn of the earlier and the later Session of the [case], on an empty store. */
    private fun run(case: SparringCase, variant: Variant): Pair<List<TurnReuse>, List<TurnReuse>> {
        val db = Files.createTempDirectory("prefix-reuse").resolve("personal-assistant.sqlite")
        val model = StubModel()
        return SpringApplicationBuilder(Application::class.java)
            .initializers({ context: ConfigurableApplicationContext -> context.beanFactory.addBeanPostProcessor(model) })
            // The stub replaces the gateway, but the oMLX one still binds its model name.
            .run("--server.port=0", "--personal-assistant.db-path=$db", "--omlx.model=stub", *variant.args.toTypedArray())
            .use { app ->
                val sessions = app.getBean(SessionRepository::class.java)
                val service = app.getBean(ReplyService::class.java)
                val tokens = app.getBean(TokenCounter::class.java)
                val later = Instant.now().minus(Duration.ofMinutes(2L * case.turns.size + 10))
                val earlier = later.minus(Duration.ofDays(case.gapDays))

                fun converse(opened: Instant, batches: List<List<String>>): Pair<SessionId, List<TurnReuse>> {
                    model.prompts.clear()
                    val id = sessions.open(Session(SessionId.mint(), opened, null, emptyList()))
                    batches.forEachIndexed { turn, texts ->
                        val at = opened.plus(Duration.ofMinutes(2L * turn))
                        service.replyNow(id, sessions.append(id, texts.mapIndexed { index, text -> UserMessage(MessageId.mint(), at.plusSeconds(index * 10L), text) }))
                    }
                    return id to model.prompts.mapIndexed { index, prompt -> reuse(model.prompts.getOrNull(index - 1), prompt, tokens) }
                }

                val (first, earlierTurns) = converse(earlier, case.earlier)
                app.getBean(SessionService::class.java).close(first)
                app.getBean(ConsolidationService::class.java).writePendingSummaries()
                earlierTurns to converse(later, case.turns.map { it.say }).second
            }
    }

    private fun reuse(previous: Context?, prompt: Context, tokens: TokenCounter): TurnReuse {
        val text = render(prompt)
        if (previous == null) return TurnReuse(tokens.count(text), 0, null)

        val before = render(previous) + render(AssistantMessage(MessageId.mint(), Instant.EPOCH, REPLY, emptyList()))
        val common = text.commonPrefixWith(before).length
        return TurnReuse(tokens.count(text), tokens.count(text.take(common)), breakAt(common, previous, prompt))
    }

    /** The part of [prompt] that holds its character [offset] in the rendered text. */
    private fun breakAt(offset: Int, previous: Context, prompt: Context): Break {
        val system = "<|im_start|>system\n"
        if (offset < system.length + prompt.system.length) {
            val inSystem = offset - system.length
            val starts = PART_HEADERS.mapValues { (_, headers) -> headers.mapNotNull { prompt.system.indexOf("\n\n$it").takeIf { i -> i >= 0 } }.minOrNull() }
            return starts.entries.lastOrNull { (_, start) -> start != null && start <= inSystem }?.key ?: Break.PART_1
        }
        val previousBatch = previous.currentBatch().map { it.id }.toSet()
        val currentBatch = prompt.currentBatch().map { it.id }.toSet()
        var end = system.length + prompt.system.length + END.length
        for (message in prompt.messages) {
            end += render(message).length
            if (offset < end) {
                return when (message.id) {
                    in currentBatch -> Break.CURRENT
                    in previousBatch -> Break.PREVIOUS_BATCH
                    else -> Break.PART_5
                }
            }
        }
        return Break.CURRENT
    }

    private fun Context.currentBatch() = messages.takeLastWhile { it is UserMessage }

    private fun render(context: Context) = "<|im_start|>system\n${context.system}$END" + context.messages.joinToString("") { render(it) }

    private fun render(message: Message) =
        "<|im_start|>${if (message is UserMessage) "user" else "assistant"}\n${message.text}$END"

    companion object {
        private const val END = "<|im_end|>\n"
        private const val THREAD = "house move"
        private const val INTENT = "Think through the plan."
        private const val SUMMARY = "The user is planning a move and weighs the city, the budget and the date."
        private val MESSAGE = Regex("""\[(\d+)] (.*)""")

        /** About 170 tokens, the length of a short sparring reply. */
        private val REPLY =
            "That gives us something to work with. Before we go further, tell me which of these you would give up first " +
                "if the numbers do not add up, and why that one. I ask because the choice you make under pressure says more " +
                "about what matters to you than the list you wrote when nothing was at stake. If you cannot pick, that is an " +
                "answer too, and we can look at what makes the choice hard. What would make you regret this in a year?"

        private val PART_HEADERS =
            linkedMapOf(
                Break.PART_2 to listOf("The user's preferences"),
                Break.PART_3 to listOf("The thread of this conversation:", "Threads that match this conversation:"),
                Break.PART_4 to listOf("Facts the user stated earlier"),
            )
    }
}
