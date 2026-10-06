package community.flock.personalassistant.connector.gmail

import java.net.URI
import java.net.URLEncoder
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration

// The only class in this module that opens a network connection. EgressTest enforces that.
class HttpTransport(
    private val client: HttpClient = HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(10)).build(),
) {
    data class Response(
        val status: Int,
        val body: String,
    )

    fun get(
        url: String,
        bearerToken: String,
    ): Response =
        send(
            HttpRequest
                .newBuilder(URI.create(url))
                .timeout(REQUEST_TIMEOUT)
                .header("Authorization", "Bearer $bearerToken")
                .GET()
                .build(),
        )

    fun postJson(
        url: String,
        bearerToken: String,
        json: String,
    ): Response =
        send(
            HttpRequest
                .newBuilder(URI.create(url))
                .timeout(REQUEST_TIMEOUT)
                .header("Authorization", "Bearer $bearerToken")
                .header("Content-Type", "application/json")
                .POST(HttpRequest.BodyPublishers.ofString(json))
                .build(),
        )

    fun postForm(
        url: String,
        form: Map<String, String>,
    ): Response =
        send(
            HttpRequest
                .newBuilder(URI.create(url))
                .timeout(REQUEST_TIMEOUT)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .POST(HttpRequest.BodyPublishers.ofString(form.entries.joinToString("&") { (k, v) -> "${encode(k)}=${encode(v)}" }))
                .build(),
        )

    private fun send(request: HttpRequest): Response =
        client.send(request, HttpResponse.BodyHandlers.ofString()).let { Response(it.statusCode(), it.body()) }

    private companion object {
        val REQUEST_TIMEOUT: Duration = Duration.ofSeconds(30)
    }
}

fun encode(value: String): String = URLEncoder.encode(value, Charsets.UTF_8)
