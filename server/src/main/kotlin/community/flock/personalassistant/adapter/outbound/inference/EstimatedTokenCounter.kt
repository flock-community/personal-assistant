package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.domain.context.TokenCounter
import org.springframework.stereotype.Component

/** About 3.5 characters per token; overcounts English, which keeps prompts inside the window. */
@Component
class EstimatedTokenCounter : TokenCounter {
    override fun count(text: String) = (text.length * 2 + 6) / 7
}
