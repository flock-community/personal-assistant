package community.flock.personalassistant.adapter

import community.flock.personalassistant.adapter.outbound.connector.gmail.ConnectorCallFailed
import community.flock.personalassistant.adapter.outbound.connector.gmail.ConnectorProcess
import community.flock.personalassistant.adapter.outbound.connector.gmail.GmailConnector
import community.flock.personalassistant.connector.gmail.FakeGoogle
import community.flock.personalassistant.domain.connector.ApprovalChoice
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import java.io.File
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** ADR 0022: the backend starts the real Connector distribution and speaks MCP to it. Google is a fake on this machine. */
class GmailConnectorTest : FunSpec() {
    private val command = File("connector-gmail/build/install/connector-gmail/bin/connector-gmail").absolutePath

    private fun connectorOver(google: FakeGoogle, callTimeout: Duration = 30.seconds) =
        ConnectorProcess(
            listOf(command),
            mapOf(
                "JAVA_HOME" to System.getProperty("java.home"),
                "PATH" to "/usr/bin:/bin",
                "GMAIL_CLIENT_ID" to "fake-client-id",
                "GMAIL_CLIENT_SECRET" to "fake-client-secret",
                "GMAIL_REFRESH_TOKEN" to "fake-refresh-token",
                "GMAIL_API_BASE_URL" to google.baseUrl,
                "GMAIL_OAUTH_BASE_URL" to google.baseUrl,
            ),
            callTimeout,
        )

    init {
        timeout = 60_000

        test("the Connector offers exactly four tools: three Lookups, and modify_labels as the one Outward Act without always") {
            val connector = GmailConnector(ConnectorProcess(emptyList(), emptyMap()))

            connector.name shouldBe "gmail"
            connector.tools.map { it.name } shouldContainExactly listOf("search_messages", "get_message", "list_labels", "modify_labels")
            connector.tools.filter { it.kind.name == "LOOKUP" }.map { it.name } shouldContainExactly listOf("search_messages", "get_message", "list_labels")
            connector.tools.filter { it.kind.name == "LOOKUP" }.forEach { it.offered shouldContainExactly setOf(ApprovalChoice.ONCE, ApprovalChoice.SESSION, ApprovalChoice.ALWAYS, ApprovalChoice.DENY) }
            val modify = connector.tools.single { it.name == "modify_labels" }
            modify.kind.name shouldBe "OUTWARD_ACT"
            modify.offered shouldContainExactly setOf(ApprovalChoice.ONCE, ApprovalChoice.SESSION, ApprovalChoice.DENY)
        }

        test("a search reaches the fake Google through the Connector process and returns the invented mail") {
            FakeGoogle().use { google ->
                val process = connectorOver(google)
                try {
                    val answer = GmailConnector(process).call("search_messages", """{"query":"invoice"}""")

                    answer shouldContain "INV-0001"
                    google.gmailRequests.first().query["q"] shouldBe listOf("invoice")
                } finally {
                    process.stop()
                }
            }
        }

        test("list_labels and modify_labels reach the fake Google through the Connector process") {
            FakeGoogle().use { google ->
                val process = connectorOver(google)
                try {
                    val connector = GmailConnector(process)

                    connector.call("list_labels", "{}") shouldContain "Paid"
                    connector.call("modify_labels", """{"message_id":"m-plain","add":["Paid"]}""") shouldContain "Paid"

                    google.modifyRequests.single().path shouldBe "/gmail/v1/users/me/messages/m-plain/modify"
                    google.labelIdsOfMail.getValue("m-plain").contains("Label_1") shouldBe true
                    shouldThrow<ConnectorCallFailed> { connector.call("modify_labels", """{"message_id":"m-plain","add":["TRASH"]}""") }
                    google.modifyRequests.size shouldBe 1
                } finally {
                    process.stop()
                }
            }
        }

        test("a tool error from the Connector is a ConnectorCallFailed that carries no mail text") {
            FakeGoogle().use { google ->
                val process = connectorOver(google)
                try {
                    val failure = shouldThrow<ConnectorCallFailed> { GmailConnector(process).call("get_message", """{"id":"m-nope"}""") }

                    failure.message shouldNotContain "404"
                } finally {
                    process.stop()
                }
            }
        }

        test("arguments that are not a JSON object are refused before the process is asked") {
            FakeGoogle().use { google ->
                val process = connectorOver(google)
                try {
                    shouldThrow<ConnectorCallFailed> { GmailConnector(process).call("search_messages", "[1]") }
                    google.requests.size shouldBe 0
                } finally {
                    process.stop()
                }
            }
        }

        test("a process that was killed is started again by the next call") {
            FakeGoogle().use { google ->
                val process = connectorOver(google)
                try {
                    val connector = GmailConnector(process)
                    connector.call("search_messages", """{"query":"invoice"}""") shouldContain "INV-0001"
                    // The JDK cuts a command line at 4096 bytes, which under a long checkout path ends inside the classpath.
                    ProcessHandle.current().children().forEach { child ->
                        val line = child.info().commandLine().orElse("")
                        if (child.info().command().orElse("").contains("connector-gmail") || line.contains("connector.gmail") || line.contains("connector-gmail")) child.destroyForcibly()
                    }
                    Thread.sleep(500)

                    connector.call("search_messages", """{"query":"invoice"}""") shouldContain "INV-0001"
                    google.tokenRequests().size shouldBe 2
                } finally {
                    process.stop()
                }
            }
        }

        test("a Connector that does not answer in time is stopped, and the next call starts a fresh one") {
            FakeGoogle().use { google ->
                val process = connectorOver(google, callTimeout = 1.seconds)
                try {
                    val connector = GmailConnector(process)
                    connector.call("search_messages", """{"query":"warm up"}""") shouldContain "INV-0001"
                    google.gmailDelayMillis = 4_000

                    shouldThrow<ConnectorCallFailed> { connector.call("search_messages", """{"query":"invoice"}""") }
                    google.gmailDelayMillis = 0

                    connector.call("search_messages", """{"query":"invoice"}""") shouldContain "INV-0001"
                    google.tokenRequests().size shouldBe 2
                } finally {
                    process.stop()
                }
            }
        }

        test("a Connector that is not there fails the call and does not hang") {
            shouldThrow<ConnectorCallFailed> { ConnectorProcess(listOf("/nonexistent/connector"), emptyMap()).callTool("x", kotlinx.serialization.json.JsonObject(emptyMap())) }
        }
    }

    private fun FakeGoogle.tokenRequests() = requests.filter { it.path == "/token" }
}
