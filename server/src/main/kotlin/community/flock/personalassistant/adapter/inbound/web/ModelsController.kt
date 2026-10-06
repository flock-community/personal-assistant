package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.endpoint.GetModels
import community.flock.personalassistant.api.model.MachineMemory
import community.flock.personalassistant.api.model.ModelFitLabel
import community.flock.personalassistant.api.model.ModelOption
import community.flock.personalassistant.api.model.ModelsOverview
import community.flock.personalassistant.api.model.Problem
import community.flock.personalassistant.application.service.ModelRow
import community.flock.personalassistant.application.service.ModelsReport
import community.flock.personalassistant.application.service.ModelsService
import org.springframework.web.bind.annotation.RestController

@RestController
class ModelsController(
    private val models: ModelsService,
) : GetModels.Handler {
    override suspend fun getModels(request: GetModels.Request): GetModels.Response<*> =
        models.overview()?.let { GetModels.Response200(it.toDto()) }
            ?: GetModels.Response409(Problem("hardware-unknown", "The memory of this machine could not be read"))

    private fun ModelsReport.toDto() =
        ModelsOverview(
            machine = MachineMemory(hardware.description, hardware.memoryBytes, hardware.gpuBudgetBytes),
            contextTokens = contextTokens.toLong(),
            running = running,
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
