package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.http.HttpHeaders
import org.springframework.stereotype.Component
import org.springframework.web.client.RestClient

@Component
@ConditionalOnProperty("inference.engine", havingValue = "omlx", matchIfMissing = true)
@EnableConfigurationProperties(OmlxProperties::class)
class OmlxModelGateway(
    private val properties: OmlxProperties,
    restClientBuilder: RestClient.Builder,
) : ModelGateway {
    private val restClient = restClientBuilder.clone().baseUrl(properties.baseUrl).build()
    private val embeddingClient = restClientBuilder.embeddingClient(properties.baseUrl)

    override fun reply(context: Context): String {
        val response = restClient.chatCompletion(properties.model, context, properties.enableThinking)
        checkNoWarning(response.headers)
        return response.body.firstContent("oMLX")
    }

    override fun extract(prompt: ExtractionPrompt): ExtractionReply {
        val response = restClient.extraction(properties.model, prompt)
        checkNoWarning(response.headers)
        return parseExtraction(response.body.firstContent("oMLX"))
    }

    override fun summarize(prompt: ThreadSummaryPrompt): String {
        val response = restClient.threadSummary(properties.model, prompt)
        checkNoWarning(response.headers)
        return response.body.firstContent("oMLX")
    }

    override fun embedStatements(statements: List<String>): List<FloatArray> = embeddingClient.embeddings(properties.embeddingModel, statements)

    override fun embedQuery(query: String): FloatArray = embeddingClient.embeddings(properties.embeddingModel, listOf(recallQueryInput(query))).single()

    // ADR 0005: a Warning header means oMLX fell back from schema enforcement to a prompt instruction.
    private fun checkNoWarning(headers: HttpHeaders) {
        headers.getFirst(HttpHeaders.WARNING)?.let { error("oMLX replied with a Warning header: $it") }
    }
}
