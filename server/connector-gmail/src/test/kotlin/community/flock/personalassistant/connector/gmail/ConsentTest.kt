package community.flock.personalassistant.connector.gmail

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldStartWith
import java.net.URI
import java.net.URLDecoder
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse

class ConsentTest : FunSpec() {
    init {
        test("the consent flow asks for gmail.readonly with PKCE on a loopback port and returns the refresh token") {
            FakeGoogle().use { google ->
                val config = ConnectorConfig("fake-client-id", "fake-client-secret", "", oauthBaseUrl = google.baseUrl)
                var announced = ""

                val token =
                    Consent(config, HttpTransport(), authorizationUrl = "https://consent.example.invalid/auth").run { url ->
                        announced = url
                        val query = parse(url)
                        HttpClient.newHttpClient().send(
                            HttpRequest.newBuilder(URI.create("${query.getValue("redirect_uri")}/?code=fake-code&state=${query.getValue("state")}")).build(),
                            HttpResponse.BodyHandlers.discarding(),
                        )
                    }

                token shouldBe "granted-refresh-token"
                announced shouldStartWith "https://consent.example.invalid/auth?"
                val query = parse(announced)
                query["scope"] shouldBe "https://www.googleapis.com/auth/gmail.readonly"
                query["code_challenge_method"] shouldBe "S256"
                query.getValue("redirect_uri") shouldStartWith "http://127.0.0.1:"
                val exchange = google.tokenRequests.single().form
                exchange["grant_type"] shouldBe "authorization_code"
                exchange["code"] shouldBe "fake-code"
                exchange["redirect_uri"] shouldBe query["redirect_uri"]
                Consent.challenge(exchange.getValue("code_verifier")) shouldBe query["code_challenge"]
            }
        }
    }

    private fun parse(url: String): Map<String, String> =
        url.substringAfter("?").split("&").associate { it.substringBefore("=") to URLDecoder.decode(it.substringAfter("="), Charsets.UTF_8) }
}
