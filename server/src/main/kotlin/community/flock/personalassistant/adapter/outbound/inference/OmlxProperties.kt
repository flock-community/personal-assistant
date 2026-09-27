package community.flock.personalassistant.adapter.outbound.inference

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("omlx")
data class OmlxProperties(
    val baseUrl: String,
    val model: String,
    // oMLX serves every model in its model directory, the embedding model too (ADR 0017).
    val embeddingModel: String,
    // Qwen thinks before it answers by default: about 4 times the tokens and 10 times the wall time on a short reply.
    val enableThinking: Boolean = false,
    // Sent as an Authorization: Bearer header when non-blank. Empty by default so an unauthenticated server keeps working.
    val apiKey: String = "",
)
