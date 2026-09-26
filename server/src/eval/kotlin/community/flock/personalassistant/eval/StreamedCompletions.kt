package community.flock.personalassistant.eval

import community.flock.personalassistant.adapter.outbound.inference.ChatCompletionRequest
import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper
import tools.jackson.databind.node.ObjectNode
import tools.jackson.module.kotlin.kotlinModule
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration

/** One chat completion as the benchmark timed it. [firstTokenMs] is null when the model streamed no text. */
data class TimedCall(
    val kind: String,
    val promptTokens: Int?,
    val cachedTokens: Int?,
    val outputTokens: Int?,
    val firstTokenMs: Long?,
    val totalMs: Long,
) {
    /** Prompt tokens not taken from the cache, per second until the first token. */
    val prefillPerSecond: Double?
        get() = if (promptTokens == null || firstTokenMs == null || firstTokenMs == 0L) null else (promptTokens - (cachedTokens ?: 0)) * 1000.0 / firstTokenMs

    /** Output tokens after the first, per second after the first. */
    val generationPerSecond: Double?
        get() = if (outputTokens == null || firstTokenMs == null || outputTokens < 2 || totalMs <= firstTokenMs) null else (outputTokens - 1) * 1000.0 / (totalMs - firstTokenMs)
}

/**
 * Sends the gateway's chat completion requests streamed, with the usage in the last chunk, so the time to the first token
 * can be measured. The body is the request the app sends plus `stream` and `stream_options`.
 */
class StreamedCompletions(private val baseUrl: String) {
    private val http = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(2)).build()
    private val json = JsonMapper.builder().addModule(kotlinModule()).build()

    fun send(kind: String, request: ChatCompletionRequest): Pair<String, TimedCall> {
        val body = json.valueToTree<ObjectNode>(request).put("stream", true)
        body.putObject("stream_options").put("include_usage", true)
        val started = System.nanoTime()
        val response =
            http.send(
                HttpRequest.newBuilder(URI("$baseUrl/v1/chat/completions"))
                    // The app's read timeout (application.yml).
                    .timeout(Duration.ofSeconds(120))
                    .header("Content-Type", "application/json")
                    .POST(HttpRequest.BodyPublishers.ofString(json.writeValueAsString(body)))
                    .build(),
                HttpResponse.BodyHandlers.ofLines(),
            )
        check(response.statusCode() == 200) { "the model server answered the $kind call with status ${response.statusCode()}" }
        // ADR 0005: a Warning header means oMLX fell back from schema enforcement to a prompt instruction.
        response.headers().firstValue("Warning").ifPresent { error("the model server answered the $kind call with a Warning header: $it") }

        val text = StringBuilder()
        var firstToken: Long? = null
        var usage: JsonNode? = null
        response.body().forEach { line ->
            val data = line.removePrefix("data:").trim()
            if (!line.startsWith("data:") || data == "[DONE]") return@forEach
            val chunk = json.readTree(data)
            val delta = chunk.path("choices").path(0).path("delta")
            val content = delta.path("content").stringValue("")
            // A thinking model streams its reasoning first; that is still the first token the engine produced.
            if (firstToken == null && (content.isNotEmpty() || delta.path("reasoning_content").stringValue("").isNotEmpty())) firstToken = System.nanoTime()
            text.append(content)
            chunk.path("usage").takeIf { it.isObject }?.let { usage = it }
        }
        val ended = System.nanoTime()

        fun count(node: JsonNode?) = node?.takeIf { it.isNumber }?.intValue()
        return text.toString() to
            TimedCall(
                kind = kind,
                promptTokens = count(usage?.path("prompt_tokens")),
                cachedTokens = count(usage?.path("prompt_tokens_details")?.path("cached_tokens")),
                outputTokens = count(usage?.path("completion_tokens")),
                firstTokenMs = firstToken?.let { (it - started) / 1_000_000 },
                totalMs = (ended - started) / 1_000_000,
            )
    }
}
