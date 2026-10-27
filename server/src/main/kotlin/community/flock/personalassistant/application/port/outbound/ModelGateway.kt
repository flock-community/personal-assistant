package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.connector.ModelTool
import community.flock.personalassistant.domain.connector.ToolCall
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.notebook.PagePrompt

interface ModelGateway {
    fun reply(context: Context): String

    /**
     * The reply, as the model writes it: [onDelta] gets each next piece of the text, in order (docs/spec/streaming.md).
     * A gateway that cannot stream answers with one piece.
     */
    fun streamReply(context: Context, onDelta: (String) -> Unit): StreamedReply = StreamedReply(reply(context), null, null).also { onDelta(it.text) }

    /**
     * One turn of the model with [tools] on offer: the reply, or a call it asks for. The [exchanges] are the calls the
     * turn made so far and what came of them, which follow the Messages of [context]. [onDelta] gets the text the model writes.
     * A gateway that does not call tools answers with the reply.
     */
    fun streamTurn(context: Context, tools: List<ModelTool>, exchanges: List<ToolExchange>, onDelta: (String) -> Unit): ModelTurn =
        ModelTurn.Reply(streamReply(context, onDelta))

    /**
     * Runs one extraction pass. The engine enforces the reply schema during sampling (ADR 0005).
     * Throws [UnparseableExtraction] when the model answered with output that does not parse.
     */
    fun extract(prompt: ExtractionPrompt): ExtractionReply

    /** Writes the text of one Thread summary (Consolidation). */
    fun summarize(prompt: ThreadSummaryPrompt): String

    /** Writes the body of one Notebook page (ADR 0025). */
    fun writePage(prompt: PagePrompt): String

    /** Embeds each Statement, in the order given (ADR 0017). */
    fun embedStatements(statements: List<String>): List<FloatArray>

    /** Embeds the text Recall searches with (ADR 0017). */
    fun embedQuery(query: String): FloatArray

    /** The chat models the model server serves, and the one the calls above use (ADR 0024). Throws [ModelsUnavailable]. */
    fun models(): ServedModels

    /** Makes the calls above use [name], from the next call on and until the backend restarts (ADR 0024). Throws [ModelsUnavailable]. */
    fun switchModel(name: String): ModelSwitch
}

/** [current] is null while the model server serves no chat model. The embedding model is never in [available]. */
data class ServedModels(val current: String?, val available: List<String>)

sealed interface ModelSwitch {
    data class Switched(val models: ServedModels) : ModelSwitch

    data class NotServed(val models: ServedModels) : ModelSwitch

    /** The model server serves only the model it started with (llama.cpp, ADR 0005). */
    data object Fixed : ModelSwitch
}

sealed interface ModelTurn {
    data class Reply(val reply: StreamedReply) : ModelTurn

    /** The model asked for [call] instead of replying. When it asked for several, this is the first and [ignoredCalls] counts the others. */
    data class ToolRequest(val call: ToolCall, val ignoredCalls: Int = 0) : ModelTurn
}

/** The model server did not list its models. */
class ModelsUnavailable(cause: Throwable) : RuntimeException(cause)

/** A streamed reply, with the token counts the model reported, when it reported them. */
data class StreamedReply(val text: String, val promptTokens: Int?, val completionTokens: Int?)

/** The model answered the Extraction turn, but its output does not parse. Running it again is a later decision (ADR 0015). */
class UnparseableExtraction(cause: Throwable) : RuntimeException(cause)
