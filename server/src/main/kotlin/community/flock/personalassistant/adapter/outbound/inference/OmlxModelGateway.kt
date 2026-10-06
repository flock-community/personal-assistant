package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelTurn
import community.flock.personalassistant.application.port.outbound.StreamedReply
import community.flock.personalassistant.domain.connector.ModelTool
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import org.slf4j.LoggerFactory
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
    private val restClient = restClientBuilder.clone().baseUrl(properties.baseUrl).authorized(properties.apiKey).build()
    private val embeddingClient = restClientBuilder.embeddingClient(properties.baseUrl, properties.apiKey)
    private val log = LoggerFactory.getLogger(javaClass)

    override fun reply(context: Context): String {
        val response = restClient.chatCompletion(properties.model, context, properties.enableThinking)
        checkNoWarning(response.headers)
        logUsage("reply", response.body?.usage)
        return response.body.firstContent("oMLX")
    }

    override fun streamReply(context: Context, onDelta: (String) -> Unit): StreamedReply =
        restClient.streamingChatCompletion(properties.model, context, properties.enableThinking, "oMLX", onDelta, ::checkNoWarning)
            .also { logUsage("reply", it.usage) }
            .toReply()

    override fun streamTurn(context: Context, tools: List<ModelTool>, exchanges: List<ToolExchange>, onDelta: (String) -> Unit): ModelTurn =
        restClient.streamingChatCompletion(properties.model, context, properties.enableThinking, "oMLX", onDelta, ::checkNoWarning, tools, exchanges)
            .also { logUsage("reply", it.usage) }
            .toTurn()

    override fun extract(prompt: ExtractionPrompt): ExtractionReply {
        val response = restClient.extraction(properties.model, prompt)
        checkNoWarning(response.headers)
        logUsage("extraction", response.body?.usage)
        return parseExtraction(response.body.firstContent("oMLX"))
    }

    override fun summarize(prompt: ThreadSummaryPrompt): String {
        val response = restClient.threadSummary(properties.model, prompt)
        checkNoWarning(response.headers)
        return response.body.firstContent("oMLX")
    }

    override fun embedStatements(statements: List<String>): List<FloatArray> = embeddingClient.embeddings(properties.embeddingModel, statements)

    override fun embedQuery(query: String): FloatArray = embeddingClient.embeddings(properties.embeddingModel, listOf(recallQueryInput(query))).single()

    /**
     * oMLX reports the prompt size, the tokens it took from its prefix cache and the time of the whole call, in a whole
     * response and in the last event of a streamed one.
     * Threat model, logging requirement 1: counts and timings only.
     */
    private fun logUsage(call: String, usage: ChatCompletionResponse.Usage?) {
        log.debug(
            "oMLX prompt call={} promptTokens={} reusedTokens={} totalMs={}",
            call,
            usage?.promptTokens,
            usage?.promptTokensDetails?.cachedTokens,
            usage?.totalTime?.let { (it * 1000).toLong() },
        )
    }

    // ADR 0005: a Warning header means oMLX fell back from schema enforcement to a prompt instruction.
    private fun checkNoWarning(headers: HttpHeaders) {
        headers.getFirst(HttpHeaders.WARNING)?.let { error("oMLX replied with a Warning header: $it") }
    }
}
