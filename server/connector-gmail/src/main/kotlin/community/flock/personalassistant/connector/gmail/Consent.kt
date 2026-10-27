package community.flock.personalassistant.connector.gmail

import com.sun.net.httpserver.HttpServer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.net.InetAddress
import java.net.InetSocketAddress
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit

// The one-time OAuth consent flow for an installed app: a loopback redirect on an ephemeral port, with PKCE.
// It writes no files. It hands the refresh token back for the user to paste into .env.
class Consent(
    private val config: ConnectorConfig,
    private val http: HttpTransport,
    private val authorizationUrl: String = AUTHORIZATION_URL,
) {
    // [announce] receives the URL the user opens in a browser. Returns the refresh token.
    fun run(announce: (String) -> Unit): String {
        val verifier = randomUrlSafe(64)
        val state = randomUrlSafe(16)
        val code = CompletableFuture<String>()

        val listener = HttpServer.create(InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0)
        listener.createContext("/") { exchange ->
            val params = runCatching { parseQuery(exchange.requestURI.rawQuery.orEmpty()) }.getOrNull()
            val (status, message) =
                when {
                    params == null || params["state"] != state -> 400 to "Unexpected request."
                    code.isDone -> 400 to "Consent was already handled."
                    params["error"] != null -> {
                        code.completeExceptionally(IllegalStateException("consent was refused"))
                        400 to "Consent was refused. Return to the terminal."
                    }
                    params["code"] == null -> 400 to "Unexpected request."
                    else -> {
                        code.complete(params.getValue("code"))
                        200 to "Consent received. You can close this tab."
                    }
                }
            exchange.sendResponseHeaders(status, message.length.toLong())
            exchange.responseBody.use { it.write(message.toByteArray()) }
        }
        listener.start()
        try {
            val redirectUri = "http://127.0.0.1:${listener.address.port}"
            announce(authorizationRequestUrl(redirectUri, state, challenge(verifier)))
            val authorizationCode =
                try {
                    code.get(TIMEOUT_MINUTES, TimeUnit.MINUTES)
                } catch (failed: ExecutionException) {
                    throw failed.cause ?: failed
                }
            return exchangeForRefreshToken(authorizationCode, verifier, redirectUri)
        } finally {
            listener.stop(0)
        }
    }

    private fun authorizationRequestUrl(
        redirectUri: String,
        state: String,
        challenge: String,
    ): String =
        authorizationUrl + "?" +
            mapOf(
                "client_id" to config.clientId,
                "redirect_uri" to redirectUri,
                "response_type" to "code",
                "scope" to SCOPE,
                "state" to state,
                "code_challenge" to challenge,
                "code_challenge_method" to "S256",
                "access_type" to "offline",
                "prompt" to "consent",
            ).entries.joinToString("&") { (k, v) -> "$k=${encode(v)}" }

    private fun exchangeForRefreshToken(
        code: String,
        verifier: String,
        redirectUri: String,
    ): String {
        val response =
            http.postForm(
                config.tokenUrl,
                mapOf(
                    "grant_type" to "authorization_code",
                    "code" to code,
                    "code_verifier" to verifier,
                    "redirect_uri" to redirectUri,
                    "client_id" to config.clientId,
                    "client_secret" to config.clientSecret,
                ),
            )
        check(response.status == 200) { "token endpoint answered HTTP ${response.status}" }
        return checkNotNull(Json.parseToJsonElement(response.body).jsonObject["refresh_token"]?.jsonPrimitive?.content) {
            "no refresh token came back; revoke the app at myaccount.google.com/permissions and run this again"
        }
    }

    private fun parseQuery(query: String): Map<String, String> =
        query
            .split("&")
            .filter { it.contains("=") }
            .associate { it.substringBefore("=") to java.net.URLDecoder.decode(it.substringAfter("="), Charsets.UTF_8) }

    companion object {
        // Opened by the user's browser. The process itself never contacts this host.
        const val AUTHORIZATION_URL = "https://accounts.google.com/o/oauth2/v2/auth"
        // gmail.modify can also send mail and delete it. The tool allow-list in GmailMcpServer is what keeps this process to labels.
        const val SCOPE = "https://www.googleapis.com/auth/gmail.modify"
        private const val TIMEOUT_MINUTES = 5L

        fun challenge(verifier: String): String =
            Base64.getUrlEncoder().withoutPadding().encodeToString(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray()))

        private fun randomUrlSafe(bytes: Int): String =
            Base64.getUrlEncoder().withoutPadding().encodeToString(ByteArray(bytes).also { SecureRandom().nextBytes(it) })
    }
}
