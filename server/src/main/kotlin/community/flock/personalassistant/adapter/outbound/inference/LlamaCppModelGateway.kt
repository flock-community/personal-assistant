package community.flock.personalassistant.adapter.outbound.inference

import community.flock.personalassistant.application.port.outbound.ModelGateway
import community.flock.personalassistant.application.port.outbound.ModelSwitch
import community.flock.personalassistant.application.port.outbound.ModelTurn
import community.flock.personalassistant.application.port.outbound.ServedModels
import community.flock.personalassistant.application.port.outbound.StreamedReply
import community.flock.personalassistant.domain.connector.ModelTool
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.consolidation.ThreadSummaryPrompt
import community.flock.personalassistant.domain.context.Context
import community.flock.personalassistant.domain.extraction.ExtractionPrompt
import community.flock.personalassistant.domain.extraction.ExtractionReply
import community.flock.personalassistant.domain.notebook.PagePrompt
import org.slf4j.LoggerFactory
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.http.ResponseEntity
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
    private val restClient = restClientBuilder.clone().baseUrl(properties.baseUrl).authorized(properties.apiKey).build()
    private val embeddingClient = restClientBuilder.embeddingClient(properties.embeddingBaseUrl, properties.apiKey)

    private val log = LoggerFactory.getLogger(javaClass)

    // llama-server serves only the model it started with, so the request names none.
    override fun reply(context: Context): String =
        restClient.chatCompletion(null, context, properties.enableThinking).logTimings("reply").body.firstContent("llama-server")

    override fun streamReply(context: Context, onDelta: (String) -> Unit): StreamedReply =
        restClient.streamingChatCompletion(null, context, properties.enableThinking, "llama-server", onDelta)
            .also { logTimings("reply", it.timings) }
            .toReply()

    override fun streamTurn(context: Context, tools: List<ModelTool>, exchanges: List<ToolExchange>, onDelta: (String) -> Unit): ModelTurn =
        restClient.streamingChatCompletion(null, context, properties.enableThinking, "llama-server", onDelta, tools = tools, exchanges = exchanges)
            .also { logTimings("reply", it.timings) }
            .toTurn()

    override fun extract(prompt: ExtractionPrompt): ExtractionReply =
        parseExtraction(restClient.extraction(null, prompt).logTimings("extraction").body.firstContent("llama-server"))

    override fun summarize(prompt: ThreadSummaryPrompt): String =
        restClient.threadSummary(null, prompt).body.firstContent("llama-server")

    override fun writePage(prompt: PagePrompt): String =
        restClient.notebookPage(null, prompt).body.firstContent("llama-server")

    // A second llama-server serves the embedding model (ADR 0017).
    override fun embedStatements(statements: List<String>): List<FloatArray> = embeddingClient.embeddings(null, statements)

    override fun embedQuery(query: String): FloatArray = embeddingClient.embeddings(null, listOf(recallQueryInput(query))).single()

    // The chat server lists only the model it started with; the embedding model is on the other server.
    override fun models(): ServedModels = restClient.modelIds().let { ServedModels(it.firstOrNull(), it) }

    override fun switchModel(name: String): ModelSwitch = models().let { if (name == it.current) ModelSwitch.Switched(it) else ModelSwitch.Fixed }

    // Threat model, logging requirement 1: counts and timings only.
    // A streamed reply carries the same timings in its last event.
    private fun ResponseEntity<ChatCompletionResponse>.logTimings(call: String) = apply { logTimings(call, body?.timings) }

    private fun logTimings(call: String, timings: ChatCompletionResponse.Timings?) =
        log.debug("llama-server prompt call={} processedTokens={} reusedTokens={} promptMs={}", call, timings?.promptN, timings?.cacheN, timings?.promptMs)
}
