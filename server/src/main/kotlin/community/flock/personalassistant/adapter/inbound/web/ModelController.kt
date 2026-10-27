package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.endpoint.ListModels
import community.flock.personalassistant.api.endpoint.SwitchModel
import community.flock.personalassistant.api.model.ModelList
import community.flock.personalassistant.api.model.Problem
import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelSwitch
import community.flock.personalassistant.application.port.outbound.ModelsUnavailable
import community.flock.personalassistant.application.port.outbound.ServedModels
import org.springframework.web.bind.annotation.RestController

/** The model switcher (ADR 0024). */
@RestController
class ModelController(
    private val model: ModelGateway,
) : ListModels.Handler,
    SwitchModel.Handler {
    override suspend fun listModels(request: ListModels.Request): ListModels.Response<*> =
        try {
            ListModels.Response200(model.models().toDto())
        } catch (_: ModelsUnavailable) {
            ListModels.Response503(UNAVAILABLE)
        }

    override suspend fun switchModel(request: SwitchModel.Request): SwitchModel.Response<*> =
        try {
            when (val result = model.switchModel(request.body.name)) {
                is ModelSwitch.Switched -> SwitchModel.Response200(result.models.toDto())
                is ModelSwitch.NotServed -> SwitchModel.Response400(Problem("model-not-served", "The model server serves no model named ${request.body.name}"))
                ModelSwitch.Fixed -> SwitchModel.Response409(Problem("model-fixed", "The model server serves only the model it started with"))
            }
        } catch (_: ModelsUnavailable) {
            SwitchModel.Response503(UNAVAILABLE)
        }

    private fun ServedModels.toDto() = ModelList(current, available)

    private companion object {
        val UNAVAILABLE = Problem("models-unavailable", "The model server did not answer")
    }
}
