package community.flock.personalassistant.application.port.outbound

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
     * Runs one extraction pass. The engine enforces the reply schema during sampling (ADR 0005).
     * Throws [UnparseableExtraction] when the model answered with output that does not parse.
     */
    fun extract(prompt: ExtractionPrompt): ExtractionReply

    /** Writes the text of one Thread summary (Consolidation). */
    fun summarize(prompt: ThreadSummaryPrompt): String

    /** Writes the body of one Notebook page (ADR 0023). */
    fun writePage(prompt: PagePrompt): String

    /** Embeds each Statement, in the order given (ADR 0017). */
    fun embedStatements(statements: List<String>): List<FloatArray>

    /** Embeds the text Recall searches with (ADR 0017). */
    fun embedQuery(query: String): FloatArray
}

/** A streamed reply, with the token counts the model reported, when it reported them. */
data class StreamedReply(val text: String, val promptTokens: Int?, val completionTokens: Int?)

/** The model answered the Extraction turn, but its output does not parse. Running it again is a later decision (ADR 0015). */
class UnparseableExtraction(cause: Throwable) : RuntimeException(cause)
