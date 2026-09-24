package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.domain.context.Context
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.stereotype.Component
import org.springframework.web.client.RestClient
import org.springframework.web.client.body

// ADR 0005: llama-server enforces response_format during sampling, so unlike oMLX no Warning header check is needed.
@Component
@ConditionalOnProperty("inference.engine", havingValue = "llama-cpp")
@EnableConfigurationProperties(LlamaCppProperties::class)
class LlamaCppModelGateway(
    private val properties: LlamaCppProperties,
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
                .body<ChatCompletionResponse>()

        return checkNotNull(response).choices.firstOrNull()?.message?.content ?: error("llama-server replied without choices")
    }
}
