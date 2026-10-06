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
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive

class GmailConnectorTest : FunSpec() {
    init {
        timeout = 30_000

        test("tools/list is exactly the four allow-listed tools") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val tools = connector.client.listTools().tools

                    tools.map { it.name } shouldContainExactlyInAnyOrder listOf("search_messages", "get_message", "list_labels", "modify_labels")
                    tools.single { it.name == "modify_labels" }.inputSchema.required shouldBe listOf("message_id")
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

        test("reading tools send only GET requests to Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("search_messages", mapOf("query" to "a"))
                    connector.client.callTool("get_message", mapOf("id" to "m-html"))
                    connector.client.callTool("list_labels", emptyMap())

                    google.gmailRequests.map { it.method }.toSet() shouldBe setOf("GET")
                }
            }
        }

        test("list_labels returns id, name and type per label") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val labels = connector.client.callTool("list_labels", emptyMap()).json().jsonArray

                    labels shouldHaveSize FakeGoogle.LABELS.size
                    labels.first { it.jsonObject["name"]!!.jsonPrimitive.content == "Paid" }.jsonObject.mapValues { it.value.jsonPrimitive.content } shouldBe
                        mapOf("id" to "Label_1", "name" to "Paid", "type" to "user")
                    labels.first().jsonObject.keys shouldBe setOf("id", "name", "type")
                }
            }
        }

        test("modify_labels adds and removes labels by name with one POST to the modify path of that message") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val result =
                        connector.client
                            .callTool("modify_labels", mapOf("message_id" to "m-plain", "add" to listOf("Paid", "STARRED"), "remove" to listOf("UNREAD")))
                            .json()
                            .jsonObject

                    result["added"]!!.jsonArray.map { it.jsonPrimitive.content } shouldBe listOf("Paid", "STARRED")
                    result["removed"]!!.jsonArray.map { it.jsonPrimitive.content } shouldBe listOf("UNREAD")
                    google.modifyRequests.single().path shouldBe "/gmail/v1/users/me/messages/m-plain/modify"
                    google.modifyRequests.single().authorization shouldBe "Bearer fake-access-token-1"
                    google.labelIdsOfMail.getValue("m-plain") shouldBe setOf("INBOX", "Label_1", "STARRED")
                }
            }
        }

        test("a label that does not say its type is treated as a system label, so it is refused unless it is an allowed one") {
            FakeGoogle().use { google ->
                google.labelsBody = """{"labels":[{"id":"CATEGORY_PROMOTIONS","name":"CATEGORY_PROMOTIONS"},{"id":"STARRED","name":"STARRED"},{"id":"Label_1","name":"Paid","type":"user"}]}"""
                ConnectorProcess.start(google).use { connector ->
                    val listed = connector.client.callTool("list_labels", emptyMap()).json().jsonArray
                    listed.map { it.jsonObject["type"]!!.jsonPrimitive.content } shouldBe listOf("system", "system", "user")

                    val refused = connector.client.callTool("modify_labels", mapOf("message_id" to "m-plain", "add" to listOf("CATEGORY_PROMOTIONS")))!!
                    refused.isError shouldBe true
                    refused.text() shouldBe "a label name is a system label this tool does not change"
                    google.modifyRequests shouldHaveSize 0

                    connector.client.callTool("modify_labels", mapOf("message_id" to "m-plain", "add" to listOf("STARRED")))!!.isError shouldNotBe true
                }
            }
        }

        test("modify_labels with only add or only remove is accepted") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("modify_labels", mapOf("message_id" to "m-html", "add" to listOf("Waiting")))!!.isError shouldNotBe true
                    connector.client.callTool("modify_labels", mapOf("message_id" to "m-html", "remove" to listOf("Waiting")))!!.isError shouldNotBe true

                    google.modifyRequests shouldHaveSize 2
                }
            }
        }

        test("a label name that does not exist is refused with a fixed message, and nothing is modified") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val result = connector.client.callTool("modify_labels", mapOf("message_id" to "m-plain", "add" to listOf("Nope-LEAK-MARKER")))!!

                    result.isError shouldBe true
                    result.text() shouldBe "a label name is not an existing label"
                    google.modifyRequests shouldHaveSize 0
                }
            }
        }

        test("system labels other than STARRED, IMPORTANT and UNREAD are refused, so archive and delete are impossible") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    listOf("TRASH", "SPAM", "INBOX", "SENT", "DRAFT").forEach { name ->
                        listOf("add", "remove").forEach { side ->
                            val result = connector.client.callTool("modify_labels", mapOf("message_id" to "m-plain", side to listOf("Paid", name)))!!

                            result.isError shouldBe true
                            result.text() shouldBe "a label name is a system label this tool does not change"
                        }
                    }

                    google.modifyRequests shouldHaveSize 0
                    google.labelIdsOfMail.getValue("m-plain") shouldBe setOf("INBOX", "UNREAD")
                }
            }
        }

        test("modify_labels refuses more than 5 names, no names, a label on both sides and a bad message id before it reaches Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val six = listOf("Paid", "Waiting", "STARRED", "IMPORTANT", "UNREAD", "Paid2")
                    val refusals =
                        listOf(
                            mapOf("message_id" to "m-plain", "add" to six) to "add and remove take at most 5 label names each",
                            mapOf("message_id" to "m-plain", "remove" to six) to "add and remove take at most 5 label names each",
                            mapOf("message_id" to "m-plain") to "add or remove must name at least one label",
                            mapOf("message_id" to "m-plain", "add" to listOf("Paid"), "remove" to listOf("Paid")) to "a label is both added and removed",
                            mapOf("message_id" to "../../settings", "add" to listOf("Paid")) to "message_id is not a Gmail message id",
                            mapOf("message_id" to "m-plain", "add" to "Paid-LEAK-MARKER") to "add must be a list of strings",
                            mapOf("message_id" to "m-plain", "add" to listOf(1)) to "add must be a list of strings",
                        )

                    refusals.forEach { (arguments, message) ->
                        val result = connector.client.callTool("modify_labels", arguments)!!
                        result.isError shouldBe true
                        result.text() shouldBe message
                    }

                    google.modifyRequests shouldHaveSize 0
                }
            }
        }

        test("modify_labels on a message Gmail does not know is a tool error with the status only") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val result = connector.client.callTool("modify_labels", mapOf("message_id" to "m-nope", "add" to listOf("Paid")))!!

                    result.isError shouldBe true
                    result.text() shouldBe "Gmail answered HTTP 404"
                }
            }
        }

        test("the only POST that reaches Gmail is the modify path, whatever the tool arguments say") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    connector.client.callTool("search_messages", mapOf("query" to "a"))
                    connector.client.callTool("list_labels", emptyMap())
                    connector.client.callTool("modify_labels", mapOf("message_id" to "m-plain", "add" to listOf("Paid")))
                    connector.client.callTool("modify_labels", mapOf("message_id" to "m-plain/send", "add" to listOf("Paid")))

                    google.gmailRequests.filter { it.method != "GET" }.map { it.method to it.path } shouldBe
                        listOf("POST" to "/gmail/v1/users/me/messages/m-plain/modify")
                }
            }
        }

        test("a tool outside the allow-list is refused as unknown and nothing reaches Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    listOf("send_message", "delete_message", "create_label").forEach { name ->
                        val refusal = connector.client.callTool(name, mapOf("id" to "m-plain"))!!

                        refusal.isError shouldBe true
                        refusal.text() shouldBe "Tool $name not found"
                    }

                    google.requests shouldHaveSize 0
                }
            }
        }

        test("get_message cuts a long body at 30000 characters and says so") {
            FakeGoogle().use { google ->
                google.mails += textMail("m-long", "a".repeat(40_000))
                google.mails += textMail("m-exact", "b".repeat(30_000))
                ConnectorProcess.start(google).use { connector ->
                    val long = connector.client.callTool("get_message", mapOf("id" to "m-long")).json().jsonObject
                    val exact = connector.client.callTool("get_message", mapOf("id" to "m-exact")).json().jsonObject

                    long["body"]!!.jsonPrimitive.content.length shouldBe 30_000
                    long["truncated"]!!.jsonPrimitive.boolean shouldBe true
                    exact["body"]!!.jsonPrimitive.content.length shouldBe 30_000
                    exact["truncated"] shouldBe null
                }
            }
        }

        test("max_results is clamped to 1..25 and a value that is not an integer is a fixed error") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    listOf(0, -5, 100).forEach { connector.client.callTool("search_messages", mapOf("query" to "x", "max_results" to it)) }
                    google.gmailRequests.filter { it.path.endsWith("/messages") }.map { it.query["maxResults"] } shouldBe
                        listOf(listOf("1"), listOf("1"), listOf("25"))

                    val bad = connector.client.callTool("search_messages", mapOf("query" to "x", "max_results" to "abc-LEAK-MARKER"))!!
                    bad.isError shouldBe true
                    bad.text() shouldBe "max_results must be an integer"
                }
            }
        }

        test("a blank or over-long query is refused before it reaches Gmail") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    val blank = connector.client.callTool("search_messages", mapOf("query" to "   "))!!
                    val long = connector.client.callTool("search_messages", mapOf("query" to "q".repeat(501)))!!
                    val atLimit = connector.client.callTool("search_messages", mapOf("query" to "q".repeat(500)))!!

                    blank.text() shouldBe "query must not be blank"
                    long.text() shouldBe "query must be at most 500 characters"
                    atLimit.isError shouldNotBe true
                    google.gmailRequests.filter { it.path.endsWith("/messages") } shouldHaveSize 1
                }
            }
        }

        test("a malformed Gmail answer gives a fixed error that does not quote the answer") {
            FakeGoogle().use { google ->
                ConnectorProcess.start(google).use { connector ->
                    google.listingBody = """{"messages": LEAK-MARKER-listing"""
                    val search = connector.client.callTool("search_messages", mapOf("query" to "x"))!!
                    google.messageBody = """{"payload": LEAK-MARKER-message"""
                    val get = connector.client.callTool("get_message", mapOf("id" to "m-plain"))!!

                    listOf(search, get).forEach {
                        it.isError shouldBe true
                        it.text() shouldBe "Gmail or the token endpoint sent something this connector could not use"
                    }
                }
            }
        }

        test("a listed id that is not a message id is skipped") {
            FakeGoogle().use { google ->
                google.listingBody = """{"messages":[{"id":"../../x"},{"id":"m-plain"}]}"""
                ConnectorProcess.start(google).use { connector ->
                    val hits = connector.client.callTool("search_messages", mapOf("query" to "x")).json().jsonArray

                    hits.map { it.jsonObject["id"]!!.jsonPrimitive.content } shouldBe listOf("m-plain")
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

    private fun textMail(
        id: String,
        body: String,
    ) = FakeGoogle.Mail(
        id,
        "snippet",
        mapOf("From" to "a@example.invalid", "Subject" to "long", "Date" to "Mon, 5 Oct 2026 09:00:00 +0000"),
        "multipart/alternative",
        """{"mimeType":"text/plain","body":{"data":"${FakeGoogle.encodeBase64Url(body)}"}}""",
    )

    private fun CallToolResult?.json() = Json.parseToJsonElement(this!!.text())

    private fun CallToolResult.text() = content.filterIsInstance<TextContent>().joinToString("") { it.text }
}
