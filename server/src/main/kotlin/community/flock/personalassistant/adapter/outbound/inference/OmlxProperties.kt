package community.flock.personalassistant.adapter.outbound.inference

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("omlx")
data class OmlxProperties(
    val baseUrl: String,
    val model: String,
)
