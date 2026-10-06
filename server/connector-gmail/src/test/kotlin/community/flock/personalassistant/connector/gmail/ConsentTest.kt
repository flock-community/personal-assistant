package community.flock.personalassistant.connector.gmail

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldHaveSize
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

        test("requests with a missing or wrong state get 400 and are ignored, then the real redirect succeeds") {
            FakeGoogle().use { google ->
                val statuses = mutableListOf<Int>()

                val token =
                    consent(google).run { url ->
                        val query = parse(url)
                        val redirect = query.getValue("redirect_uri")
                        statuses += get("$redirect/?code=attacker-code&state=wrong")
                        statuses += get("$redirect/?code=attacker-code")
                        statuses += get("$redirect/?error=access_denied&state=wrong")
                        google.tokenRequests shouldHaveSize 0
                        statuses += get("$redirect/?code=fake-code&state=${query.getValue("state")}")
                    }

                statuses shouldBe listOf(400, 400, 400, 200)
                token shouldBe "granted-refresh-token"
                google.tokenRequests.single().form["code"] shouldBe "fake-code"
            }
        }

        test("an error redirect with the right state fails the flow without a token request") {
            FakeGoogle().use { google ->
                val failure =
                    shouldThrow<IllegalStateException> {
                        consent(google).run { url ->
                            val query = parse(url)
                            get("${query.getValue("redirect_uri")}/?error=access_denied&state=${query.getValue("state")}")
                        }
                    }

                failure.message shouldBe "consent was refused"
                google.tokenRequests shouldHaveSize 0
            }
        }

        test("a malformed percent escape gets 400 and the flow still completes on a valid redirect") {
            FakeGoogle().use { google ->
                var malformedStatus = 0

                val token =
                    consent(google).run { url ->
                        val query = parse(url)
                        val redirect = query.getValue("redirect_uri")
                        malformedStatus = rawGetStatus(redirect, "/?code=%zz&state=${query.getValue("state")}")
                        get("$redirect/?code=fake-code&state=${query.getValue("state")}")
                    }

                malformedStatus shouldBe 400
                token shouldBe "granted-refresh-token"
            }
        }
    }

    private fun get(url: String) =
        HttpClient.newHttpClient().send(HttpRequest.newBuilder(URI.create(url)).build(), HttpResponse.BodyHandlers.discarding()).statusCode()

    // java.net.URI refuses a malformed escape, so this speaks HTTP directly.
    private fun rawGetStatus(
        baseUrl: String,
        pathAndQuery: String,
    ): Int =
        java.net.Socket("127.0.0.1", URI(baseUrl).port).use { socket ->
            socket.getOutputStream().write("GET $pathAndQuery HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".toByteArray())
            socket.getInputStream().bufferedReader().readLine().split(" ")[1].toInt()
        }

    private fun consent(google: FakeGoogle) = Consent(ConnectorConfig("fake-client-id", "fake-client-secret", "", oauthBaseUrl = google.baseUrl), HttpTransport(), "https://consent.example.invalid/auth")

    private fun parse(url: String): Map<String, String> =
        url.substringAfter("?").split("&").associate { it.substringBefore("=") to URLDecoder.decode(it.substringAfter("="), Charsets.UTF_8) }
}
