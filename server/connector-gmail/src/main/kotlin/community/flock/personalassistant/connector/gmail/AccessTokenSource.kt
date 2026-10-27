package community.flock.personalassistant.connector.gmail

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import java.time.Clock
import java.time.Instant

// Exchanges the refresh token for an access token and keeps the access token in memory until shortly before it expires.
class AccessTokenSource(
    private val config: ConnectorConfig,
    private val http: HttpTransport,
    private val clock: Clock = Clock.systemUTC(),
) {
    private var accessToken: String? = null
    private var expiresAt: Instant = Instant.MIN

    @Synchronized
    fun current(): String {
        accessToken?.takeIf { clock.instant().isBefore(expiresAt) }?.let { return it }
        val response =
            http.postForm(
                config.tokenUrl,
                mapOf(
                    "grant_type" to "refresh_token",
                    "refresh_token" to config.refreshToken,
                    "client_id" to config.clientId,
                    "client_secret" to config.clientSecret,
                ),
            )
        check(response.status == 200) { "token endpoint answered HTTP ${response.status}" }
        val json = Json.parseToJsonElement(response.body).jsonObject
        val token = checkNotNull(json["access_token"]?.jsonPrimitive?.content) { "token endpoint sent no access token" }
        val lifetimeSeconds = json["expires_in"]?.jsonPrimitive?.long ?: DEFAULT_LIFETIME_SECONDS
        accessToken = token
        expiresAt = clock.instant().plusSeconds(lifetimeSeconds - EXPIRY_MARGIN_SECONDS)
        return token
    }

    private companion object {
        const val DEFAULT_LIFETIME_SECONDS = 300L
        const val EXPIRY_MARGIN_SECONDS = 60L
    }
}
