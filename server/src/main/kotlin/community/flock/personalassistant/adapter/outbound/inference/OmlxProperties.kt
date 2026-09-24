package community.flock.personalassistant.adapter.outbound.inference

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("omlx")
data class OmlxProperties(
    val baseUrl: String,
    val model: String,
    // Qwen thinks before it answers by default: about 4 times the tokens and 10 times the wall time on a short reply.
    val enableThinking: Boolean = false,
)
