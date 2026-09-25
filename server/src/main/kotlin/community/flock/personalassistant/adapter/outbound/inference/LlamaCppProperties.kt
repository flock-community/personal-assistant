package community.flock.personalassistant.adapter.outbound.inference

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("llama-cpp")
data class LlamaCppProperties(
    val baseUrl: String,
    val embeddingBaseUrl: String,
    val enableThinking: Boolean = false,
)
