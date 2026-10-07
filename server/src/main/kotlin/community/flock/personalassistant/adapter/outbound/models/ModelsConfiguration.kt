package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.ModelChoiceWriter
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.application.service.ModelServing
import community.flock.personalassistant.application.service.RunningModel
import community.flock.personalassistant.domain.hardware.Engine
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import java.nio.file.Path

@Configuration
@EnableConfigurationProperties(ModelsProperties::class)
class ModelsConfiguration {
    @Bean
    fun modelServing(properties: ModelsProperties, @Value("\${inference.engine:omlx}") engineName: String) =
        ModelServing(
            engine = if (engineName == "llama-cpp") Engine.LLAMA_CPP else Engine.OMLX,
            contextTokens = properties.contextTokens,
        )

    @Bean
    fun runningModel(properties: ModelsProperties, @Value("\${omlx.model:}") omlxModel: String) =
        RunningModel(properties.running.ifBlank { omlxModel }.ifBlank { null })

    @Bean
    fun modelChoiceWriter(properties: ModelsProperties): ModelChoiceWriter =
        ModelChoiceFile(properties.choiceFile.ifBlank { null }?.let(Path::of))

    @Bean
    fun modelFiles(properties: ModelsProperties): ModelFilesOnDisk =
        ModelFiles(
            Path.of(properties.modelDir),
            ModelFiles.huggingFaceHub(System.getenv("HF_HUB_CACHE"), System.getenv("HF_HOME"), System.getProperty("user.home")),
        )
}
