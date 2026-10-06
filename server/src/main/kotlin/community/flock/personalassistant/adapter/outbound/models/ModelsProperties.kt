package community.flock.personalassistant.adapter.outbound.models

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("personal-assistant.models")
data class ModelsProperties(
    // Path of models.json, the catalog the Makefile reads too.
    val catalog: String,
    // Where make downloads MLX models to; one directory per model.
    val modelDir: String,
    val contextTokens: Int,
    // The model make serve was started with (.model). Blank when none was chosen.
    val running: String = "",
)
