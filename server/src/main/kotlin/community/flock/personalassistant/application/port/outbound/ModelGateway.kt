package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply

interface ModelGateway {
    fun reply(context: Context): String

    /**
     * Runs one extraction pass. The engine enforces the reply schema during sampling (ADR 0005).
     * Throws [UnparseableExtraction] when the model answered with output that does not parse.
     */
    fun extract(prompt: ExtractionPrompt): ExtractionReply

    /** Writes the text of one Thread summary (Consolidation). */
    fun summarize(prompt: ThreadSummaryPrompt): String

    /** Embeds each Statement, in the order given (ADR 0017). */
    fun embedStatements(statements: List<String>): List<FloatArray>

    /** Embeds the text Recall searches with (ADR 0017). */
    fun embedQuery(query: String): FloatArray
}

/** The model answered the Extraction turn, but its output does not parse. Running it again is a later decision (ADR 0015). */
class UnparseableExtraction(cause: Throwable) : RuntimeException(cause)
