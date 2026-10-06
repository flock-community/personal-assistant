package community.flock.personalassistant.connector.gmail

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe

class ConnectorConfigTest : FunSpec() {
    private val credentials = mapOf("GMAIL_CLIENT_ID" to "id", "GMAIL_CLIENT_SECRET" to "secret", "GMAIL_REFRESH_TOKEN" to "refresh")

    init {
        test("base URL overrides must be https, or http for this machine only") {
            ConnectorConfig.fromEnv(credentials + ("GMAIL_API_BASE_URL" to "https://gmail.example.invalid")).gmailBaseUrl shouldBe "https://gmail.example.invalid"
            ConnectorConfig.fromEnv(credentials + ("GMAIL_API_BASE_URL" to "http://127.0.0.1:9999")).gmailBaseUrl shouldBe "http://127.0.0.1:9999"
            ConnectorConfig.fromEnv(credentials + ("GMAIL_OAUTH_BASE_URL" to "http://localhost:9999")).oauthBaseUrl shouldBe "http://localhost:9999"

            listOf("http://gmail.example.invalid", "ftp://127.0.0.1", "not a url", "http://127.0.0.1.evil.invalid").forEach {
                shouldThrow<IllegalArgumentException> { ConnectorConfig.fromEnv(credentials + ("GMAIL_API_BASE_URL" to it)) }
                shouldThrow<IllegalArgumentException> { ConnectorConfig.fromEnv(credentials + ("GMAIL_OAUTH_BASE_URL" to it)) }
            }
        }

        test("the refusal names the variable and does not repeat the URL") {
            val error = shouldThrow<IllegalArgumentException> { ConnectorConfig.fromEnv(credentials + ("GMAIL_API_BASE_URL" to "http://secret-host.invalid")) }

            error.message!!.contains("GMAIL_API_BASE_URL") shouldBe true
            error.message!!.contains("secret-host") shouldBe false
        }
    }
}
