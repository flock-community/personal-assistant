package community.flock.personalassistant.adapter.outbound.inference

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("llama-cpp")
data class LlamaCppProperties(
    val baseUrl: String,
    // llama-server serves the one model it was started with, so the name is optional.
    val model: String? = null,
    val enableThinking: Boolean = false,
)
