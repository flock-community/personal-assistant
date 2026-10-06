package community.flock.personalassistant.connector.gmail

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactlyInAnyOrder
import io.kotest.matchers.collections.shouldHaveSize
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import io.modelcontextprotocol.kotlin.sdk.types.CallToolResult
import io.modelcontextprotocol.kotlin.sdk.types.TextContent
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

class GmailConnectorTest : FunSpec() {
    init {
        test("tools/list is exactly search_messages and get_message") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val tools = connector.client.listTools().tools

                    tools.map { it.name } shouldContainExactlyInAnyOrder listOf("search_messages", "get_message")
                    tools.single { it.name == "search_messages" }.inputSchema.required shouldBe listOf("query")
                    tools.single { it.name == "get_message" }.inputSchema.required shouldBe listOf("id")
                }
            }
        }

        test("search_messages returns id, from, subject, date and snippet per hit") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val hits = connector.client.callTool("search_messages", mapOf("query" to "invoice newer_than:7d")).json().jsonArray

                    hits shouldHaveSize 2
                    val first = hits[0].jsonObject
                    first.keys shouldBe setOf("id", "from", "subject", "date", "snippet")
                    first["id"]!!.jsonPrimitive.content shouldBe "m-plain"
                    first["from"]!!.jsonPrimitive.content shouldBe "Fake Sender <fake.sender@example.invalid>"
                    first["subject"]!!.jsonPrimitive.content shouldBe "Invoice INV-0001"
                    first["date"]!!.jsonPrimitive.content shouldBe "Mon, 5 Oct 2026 09:00:00 +0000"
                    first["snippet"]!!.jsonPrimitive.content shouldContain "INV-0001"
                    google.gmailRequests.first().query["q"] shouldBe listOf("invoice newer_than:7d")
                }
            }
        }

        test("max_results limits the hits") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("search_messages", mapOf("query" to "x", "max_results" to 1)).json().jsonArray shouldHaveSize 1
                    google.gmailRequests.first().query["maxResults"] shouldBe listOf("1")
                }
            }
        }

        test("get_message returns the headers and prefers the text/plain part") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val message = connector.client.callTool("get_message", mapOf("id" to "m-plain")).json().jsonObject

                    message["subject"]!!.jsonPrimitive.content shouldBe "Invoice INV-0001"
                    message["to"]!!.jsonPrimitive.content shouldBe "test.person@example.invalid"
                    message["body"]!!.jsonPrimitive.content shouldBe FakeGoogle.PLAIN_BODY
                }
            }
        }

        test("get_message falls back to stripped HTML") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val body = connector.client.callTool("get_message", mapOf("id" to "m-html")).json().jsonObject["body"]!!.jsonPrimitive.content

                    body shouldBe FakeGoogle.HTML_ONLY_TEXT
                }
            }
        }

        test("a missing message is reported as a tool error without leaking anything") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val result = connector.client.callTool("get_message", mapOf("id" to "m-nope"))!!

                    result.isError shouldBe true
                    result.text() shouldBe "Gmail answered HTTP 404"
                }
            }
        }

        test("a message id that is not an id never reaches Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val result = connector.client.callTool("get_message", mapOf("id" to "../../settings"))!!

                    result.isError shouldBe true
                    google.gmailRequests shouldHaveSize 0
                }
            }
        }

        test("the token is refreshed once and reused across calls") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("search_messages", mapOf("query" to "a"))
                    connector.client.callTool("get_message", mapOf("id" to "m-plain"))

                    google.tokenRequests shouldHaveSize 1
                    google.tokenRequests.single().form shouldBe
                        mapOf(
                            "grant_type" to "refresh_token",
                            "refresh_token" to "fake-refresh-token",
                            "client_id" to "fake-client-id",
                            "client_secret" to "fake-client-secret",
                        )
                    google.gmailRequests.map { it.authorization }.toSet() shouldBe setOf("Bearer fake-access-token-1")
                }
            }
        }

        test("an expired token is refreshed before the next call") {
            FakeGoogle().use { google ->
                google.accessTokenLifetimeSeconds = 1
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("get_message", mapOf("id" to "m-plain"))
                    google.accessToken = "fake-access-token-2"

                    connector.client.callTool("get_message", mapOf("id" to "m-plain"))!!.isError shouldNotBe true

                    google.tokenRequests shouldHaveSize 2
                }
            }
        }

        test("only GET requests reach Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("search_messages", mapOf("query" to "a"))
                    connector.client.callTool("get_message", mapOf("id" to "m-html"))

                    google.gmailRequests.map { it.method }.toSet() shouldBe setOf("GET")
                }
            }
        }

        test("a tool outside the allow-list is refused and nothing reaches Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    listOf("send_message", "delete_message", "modify_labels").forEach { name ->
                        val refused = runCatching { connector.client.callTool(name, mapOf("id" to "m-plain")) }
                        (refused.isFailure || refused.getOrNull()?.isError == true) shouldBe true
                    }

                    google.requests shouldHaveSize 0
                }
            }
        }

        test("the process exits when credentials are missing, naming the variables") {
            val process =
                ProcessBuilder(
                    java.io.File(System.getProperty("java.home"), "bin/java").path,
                    "-cp",
                    System.getProperty("java.class.path"),
                    "community.flock.personalassistant.connector.gmail.ConnectorMainKt",
                ).also { it.environment().clear() }.redirectErrorStream(true).start()
            val output = process.inputStream.readBytes().toString(Charsets.UTF_8)

            process.waitFor() shouldBe 2
            output shouldContain "GMAIL_CLIENT_ID, GMAIL_CLIENT_SECRET, GMAIL_REFRESH_TOKEN"
        }

        test("a failed token refresh is a tool error that does not echo the token") {
            FakeGoogle().use { google ->
                google.refreshToken = "some-other-token"
                ConnectorProcess.start(google).use { connector ->
                    val result = connector.client.callTool("search_messages", mapOf("query" to "a"))!!

                    result.isError shouldBe true
                    result.text() shouldNotContain "fake-refresh-token"
                }
            }
        }
    }

    private fun CallToolResult?.json() = Json.parseToJsonElement(this!!.text())

    private fun CallToolResult.text() = content.filterIsInstance<TextContent>().joinToString("") { it.text }
}
