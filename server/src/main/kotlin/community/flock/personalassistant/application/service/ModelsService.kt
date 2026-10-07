package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.port.outbound.ModelCatalog
import community.flock.personalassistant.application.port.outbound.ModelChoiceWriter
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Engine
import community.flock.personalassistant.domain.hardware.FitLabel
import community.flock.personalassistant.domain.hardware.Hardware
import community.flock.personalassistant.domain.hardware.ModelFit
import community.flock.personalassistant.domain.hardware.ModelFits
import org.springframework.stereotype.Service

data class ModelRow(val fit: ModelFit, val onDisk: Boolean, val running: Boolean)

/** [running] is the chat model, also when it is not in the catalog. */
data class ModelsReport(val hardware: Hardware, val contextTokens: Int, val running: String?, val switchable: Boolean, val rows: List<ModelRow>)

/** How the model server runs: the engine and the context it was given. */
data class ModelServing(val engine: Engine, val contextTokens: Int)

enum class SwitchRefusal { NOT_SUPPORTED, UNKNOWN_MODEL, HARDWARE_UNKNOWN, NOT_ON_DISK, TOO_LARGE }

sealed interface SwitchResult {
    data class Switched(val report: ModelsReport) : SwitchResult

    data class Refused(val reason: SwitchRefusal) : SwitchResult
}

@Service
class ModelsService(
    private val catalog: ModelCatalog,
    private val probe: HardwareProbe,
    private val files: ModelFilesOnDisk,
    private val serving: ModelServing,
    private val running: RunningModel,
    private val choice: ModelChoiceWriter,
) {
    /** Null when the machine's memory cannot be read. */
    fun overview(): ModelsReport? = probe.detect()?.let(::report)

    /** Switches to a catalog model that is on disk and fits. Re-selecting the running model is allowed and changes nothing. */
    @Synchronized
    fun switchTo(serveName: String): SwitchResult {
        if (serving.engine != Engine.OMLX) return SwitchResult.Refused(SwitchRefusal.NOT_SUPPORTED)
        if (catalog.all().none { it.mlx?.name == serveName }) return SwitchResult.Refused(SwitchRefusal.UNKNOWN_MODEL)
        val hardware = probe.detect() ?: return SwitchResult.Refused(SwitchRefusal.HARDWARE_UNKNOWN)
        if (serveName == running.name) return SwitchResult.Switched(report(hardware))
        val row = report(hardware).rows.single { it.fit.weights.name == serveName }
        if (!row.onDisk) return SwitchResult.Refused(SwitchRefusal.NOT_ON_DISK)
        if (row.fit.label == FitLabel.TOO_TIGHT) return SwitchResult.Refused(SwitchRefusal.TOO_LARGE)
        choice.save(serveName)
        running.switchTo(serveName)
        return SwitchResult.Switched(report(hardware))
    }

    private fun report(hardware: Hardware): ModelsReport {
        val rows =
            ModelFits.of(catalog.all(), hardware, serving.engine, serving.contextTokens)
                .map { ModelRow(it, files.present(it.weights), it.weights.name == running.name) }
        return ModelsReport(hardware, serving.contextTokens, running.name, serving.engine == Engine.OMLX && choice.available, rows)
    }
}
