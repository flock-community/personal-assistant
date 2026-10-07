package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.endpoint.GetModels
import community.flock.personalassistant.api.endpoint.ChooseModel
import community.flock.personalassistant.api.model.MachineMemory
import community.flock.personalassistant.api.model.ModelFitLabel
import community.flock.personalassistant.api.model.ModelOption
import community.flock.personalassistant.api.model.ModelsOverview
import community.flock.personalassistant.api.model.Problem
import community.flock.personalassistant.application.service.ModelRow
import community.flock.personalassistant.application.service.ModelsReport
import community.flock.personalassistant.application.service.ModelsService
import community.flock.personalassistant.application.service.SwitchRefusal
import community.flock.personalassistant.application.service.SwitchResult
import org.springframework.web.bind.annotation.RestController

@RestController
class ModelsController(
    private val models: ModelsService,
) : GetModels.Handler, ChooseModel.Handler {
    override suspend fun getModels(request: GetModels.Request): GetModels.Response<*> =
        models.overview()?.let { GetModels.Response200(it.toDto()) }
            ?: GetModels.Response409(Problem("hardware-unknown", "The memory of this machine could not be read"))

    override suspend fun chooseModel(request: ChooseModel.Request): ChooseModel.Response<*> =
        when (val result = models.switchTo(request.body.serveName)) {
            is SwitchResult.Switched -> ChooseModel.Response200(result.report.toDto())
            is SwitchResult.Refused -> ChooseModel.Response409(result.reason.toProblem())
        }

    private fun SwitchRefusal.toProblem() =
        when (this) {
            SwitchRefusal.NOT_SUPPORTED -> Problem("not-supported", "Switching the model is not supported with llama.cpp")
            SwitchRefusal.HARDWARE_UNKNOWN -> Problem("hardware-unknown", "The memory of this machine could not be read")
            SwitchRefusal.UNKNOWN_MODEL -> Problem("unknown-model", "This model is not in the catalog")
            SwitchRefusal.NOT_ON_DISK -> Problem("not-on-disk", "This model is not on disk")
            SwitchRefusal.TOO_LARGE -> Problem("too-large", "This model does not fit this machine")
        }

    private fun ModelsReport.toDto() =
        ModelsOverview(
            machine = MachineMemory(hardware.description, hardware.memoryBytes, hardware.gpuBudgetBytes),
            contextTokens = contextTokens.toLong(),
            running = running,
            switchable = switchable,
            models = rows.map { it.toDto() },
        )

    private fun ModelRow.toDto() =
        ModelOption(
            rank = fit.weights.rank.toLong(),
            name = fit.model.name,
            serveName = fit.weights.name,
            license = fit.model.license,
            sizeBytes = fit.weights.sizeBytes,
            neededBytes = fit.neededBytes,
            fit = ModelFitLabel.valueOf(fit.label.name),
            expertsOnCpu = fit.expertsOnCpu,
            recommended = fit.recommended,
            onDisk = onDisk,
            running = running,
        )
}
