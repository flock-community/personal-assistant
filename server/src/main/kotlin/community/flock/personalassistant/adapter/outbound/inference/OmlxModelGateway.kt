package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.domain.context.Context
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.http.HttpHeaders
import org.springframework.stereotype.Component
import org.springframework.web.client.RestClient
import org.springframework.web.client.toEntity

@Component
@ConditionalOnProperty("inference.engine", havingValue = "omlx", matchIfMissing = true)
@EnableConfigurationProperties(OmlxProperties::class)
class OmlxModelGateway(
    private val properties: OmlxProperties,
    restClientBuilder: RestClient.Builder,
) : ModelGateway {
    private val restClient = restClientBuilder.baseUrl(properties.baseUrl).build()

    override fun reply(context: Context): String {
        val response =
            restClient
                .post()
                .uri("/v1/chat/completions")
                .body(
                    ChatCompletionRequest(
                        properties.model,
                        context.messages.map { it.toDto() },
                        ChatTemplateKwargs(properties.enableThinking),
                    ),
                )
                .retrieve()
                .toEntity<ChatCompletionResponse>()

        // ADR 0005: a Warning header means oMLX fell back from schema enforcement to a prompt instruction.
        response.headers.getFirst(HttpHeaders.WARNING)?.let { error("oMLX replied with a Warning header: $it") }

        return checkNotNull(response.body).choices.firstOrNull()?.message?.content ?: error("oMLX replied without choices")
    }
}
