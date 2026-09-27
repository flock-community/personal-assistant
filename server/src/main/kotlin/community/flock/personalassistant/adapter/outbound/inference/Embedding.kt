package community.flock.personalassistant.adapter.outbound.inference

import com.fasterxml.jackson.annotation.JsonInclude
import org.springframework.http.HttpHeaders
import org.springframework.http.client.SimpleClientHttpRequestFactory
import org.springframework.web.client.RestClient
import org.springframework.web.client.body
import java.time.Duration

data class EmbeddingRequest(
    @param:JsonInclude(JsonInclude.Include.NON_NULL) val model: String?,
    val input: List<String>,
)

data class EmbeddingResponse(
    val data: List<Datum>,
) {
    data class Datum(val index: Int, val embedding: FloatArray)
}

// Qwen3-Embedding embeds a query with a task instruction, and a Statement without one (ADR 0017).
private const val RECALL_TASK = "Given what the user says in a conversation, retrieve the statements about the user's life that are relevant to it"

fun recallQueryInput(query: String) = "Instruct: $RECALL_TASK\nQuery:$query"

/** Adds the model server's API key as a Bearer token, when one is configured. */
fun RestClient.Builder.authorized(apiKey: String): RestClient.Builder = if (apiKey.isBlank()) this else defaultHeader(HttpHeaders.AUTHORIZATION, "Bearer $apiKey")

/**
 * A client for the embedding model with its own short timeouts. Recall embeds its query before the reply, so a slow
 * embedding server must not hold the reply for the read timeout of the chat model (ADR 0017).
 */
fun RestClient.Builder.embeddingClient(baseUrl: String, apiKey: String): RestClient =
    clone()
        .baseUrl(baseUrl)
        .authorized(apiKey)
        .requestFactory(
            SimpleClientHttpRequestFactory().apply {
                setConnectTimeout(Duration.ofSeconds(2))
                setReadTimeout(Duration.ofSeconds(10))
            },
        ).build()

/** Embeds each input, in the order given. */
fun RestClient.embeddings(model: String?, input: List<String>): List<FloatArray> {
    if (input.isEmpty()) return emptyList()
    val response =
        post()
            .uri("/v1/embeddings")
            .body(EmbeddingRequest(model, input))
            .retrieve()
            .body<EmbeddingResponse>()
    val data = checkNotNull(response).data.sortedBy { it.index }
    check(data.size == input.size) { "the embedding server returned ${data.size} embeddings for ${input.size} inputs" }
    return data.map { it.embedding }
}
