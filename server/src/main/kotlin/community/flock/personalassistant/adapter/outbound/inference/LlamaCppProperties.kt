package community.flock.personalassistant.adapter.outbound.inference

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("llama-cpp")
data class LlamaCppProperties(
    val baseUrl: String,
    val embeddingBaseUrl: String,
    val enableThinking: Boolean = false,
    // Sent as an Authorization: Bearer header when non-blank. Empty by default so an unauthenticated server keeps working.
    val apiKey: String = "",
)
