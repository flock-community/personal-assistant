package community.flock.personalassistant.adapter.outbound.models

import org.springframework.boot.context.properties.ConfigurationProperties

@ConfigurationProperties("personal-assistant.models")
data class ModelsProperties(
    // Path of models.json, the catalog the Makefile reads too.
    val catalog: String,
    // Where make downloads MLX models to; one directory per model.
    val modelDir: String,
    val contextTokens: Int,
    // The initial chat model (.model). Blank when none was chosen; omlx.model is the fallback.
    val running: String = "",
    // The .model file a switch writes. Blank: a switch is refused with an error and nothing is written.
    val choiceFile: String = "",
)
