package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.port.outbound.ModelCatalog
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Engine
import community.flock.personalassistant.domain.hardware.Hardware
import community.flock.personalassistant.domain.hardware.ModelFit
import community.flock.personalassistant.domain.hardware.ModelFits
import org.springframework.stereotype.Service

data class ModelRow(val fit: ModelFit, val onDisk: Boolean, val running: Boolean)

/** [running] is the model make serve started with, also when it is not in the catalog. */
data class ModelsReport(val hardware: Hardware, val contextTokens: Int, val running: String?, val rows: List<ModelRow>)

/** How the model server runs: the engine, the context it was given and the model it was started with. */
data class ModelServing(val engine: Engine, val contextTokens: Int, val running: String?)

@Service
class ModelsService(
    private val catalog: ModelCatalog,
    private val probe: HardwareProbe,
    private val files: ModelFilesOnDisk,
    private val serving: ModelServing,
) {
    /** Null when the machine's memory cannot be read. */
    fun overview(): ModelsReport? =
        probe.detect()?.let { hardware ->
            val rows =
                ModelFits.of(catalog.all(), hardware, serving.engine, serving.contextTokens)
                    .map { ModelRow(it, files.present(it.weights), it.weights.name == serving.running) }
            ModelsReport(hardware, serving.contextTokens, serving.running, rows)
        }
}
