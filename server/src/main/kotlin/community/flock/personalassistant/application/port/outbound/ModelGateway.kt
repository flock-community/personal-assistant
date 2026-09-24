package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply

interface ModelGateway {
    fun reply(context: Context): String

    /** Runs one extraction pass. The engine enforces the reply schema during sampling (ADR 0005). */
    fun extract(prompt: ExtractionPrompt): ExtractionReply
}
