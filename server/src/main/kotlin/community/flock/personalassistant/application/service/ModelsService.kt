package community.flock.personalassistant.application.service

import community.flock.personalassistant.adapter.outbound.models.ModelsProperties
import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.port.outbound.ModelCatalog
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Engine
import community.flock.personalassistant.domain.hardware.Hardware
import community.flock.personalassistant.domain.hardware.ModelFit
import community.flock.personalassistant.domain.hardware.ModelFits
import org.springframework.beans.factory.annotation.Value
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.stereotype.Service

data class ModelRow(val fit: ModelFit, val onDisk: Boolean, val running: Boolean)

/** [running] is the model make serve started with, also when it is not in the catalog. */
data class ModelsReport(val hardware: Hardware, val contextTokens: Int, val running: String?, val rows: List<ModelRow>)

@Service
@EnableConfigurationProperties(ModelsProperties::class)
class ModelsService(
    private val catalog: ModelCatalog,
    private val probe: HardwareProbe,
    private val files: ModelFilesOnDisk,
    private val settings: ModelsProperties,
    @Value("\${inference.engine:omlx}") engineName: String,
) {
    private val engine = if (engineName == "llama-cpp") Engine.LLAMA_CPP else Engine.OMLX

    /** Null when the machine's memory cannot be read. */
    fun overview(): ModelsReport? =
        probe.detect()?.let { hardware ->
            val rows =
                ModelFits.of(catalog.all(), hardware, engine, settings.contextTokens)
                    .map { ModelRow(it, files.present(it.weights), it.weights.name == settings.running) }
            ModelsReport(hardware, settings.contextTokens, settings.running.ifBlank { null }, rows)
        }
}
