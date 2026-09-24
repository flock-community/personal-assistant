package community.flock.personalassistant.application.port.outbound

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
}

/** The model answered the Extraction turn, but its output does not parse. Running it again is a later decision (ADR 0015). */
class UnparseableExtraction(cause: Throwable) : RuntimeException(cause)
