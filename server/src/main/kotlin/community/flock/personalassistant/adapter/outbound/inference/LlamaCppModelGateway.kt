package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.stereotype.Component
import org.springframework.web.client.RestClient

// ADR 0005: llama-server enforces response_format during sampling, so unlike oMLX no Warning header check is needed.
@Component
@ConditionalOnProperty("inference.engine", havingValue = "llama-cpp")
@EnableConfigurationProperties(LlamaCppProperties::class)
class LlamaCppModelGateway(
    private val properties: LlamaCppProperties,
    restClientBuilder: RestClient.Builder,
) : ModelGateway {
    private val restClient = restClientBuilder.clone().baseUrl(properties.baseUrl).build()
    private val embeddingClient = restClientBuilder.embeddingClient(properties.embeddingBaseUrl)

    // llama-server serves only the model it started with, so the request names none.
    override fun reply(context: Context): String =
        restClient.chatCompletion(null, context, properties.enableThinking).body.firstContent("llama-server")

    override fun extract(prompt: ExtractionPrompt): ExtractionReply =
        parseExtraction(restClient.extraction(null, prompt).body.firstContent("llama-server"))

    override fun summarize(prompt: ThreadSummaryPrompt): String =
        restClient.threadSummary(null, prompt).body.firstContent("llama-server")

    // A second llama-server serves the embedding model (ADR 0017).
    override fun embedStatements(statements: List<String>): List<FloatArray> = embeddingClient.embeddings(null, statements)

    override fun embedQuery(query: String): FloatArray = embeddingClient.embeddings(null, listOf(recallQueryInput(query))).single()
}
