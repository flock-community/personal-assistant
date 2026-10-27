package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelsUnavailable
import org.springframework.web.client.RestClient
import org.springframework.web.client.RestClientException
import org.springframework.web.client.body

data class ModelListResponse(
    val data: List<Model>,
) {
    data class Model(val id: String)
}

/** The ids of the models the server serves, in its order. */
fun RestClient.modelIds(): List<String> =
    try {
        get().uri("/v1/models").retrieve().body<ModelListResponse>()?.data.orEmpty().map { it.id }
    } catch (e: RestClientException) {
        throw ModelsUnavailable(e)
    }
