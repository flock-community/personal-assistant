package community.flock.personalassistant.connector.gmail

import io.modelcontextprotocol.kotlin.sdk.client.Client
import io.modelcontextprotocol.kotlin.sdk.client.StdioClientTransport
import io.modelcontextprotocol.kotlin.sdk.types.Implementation
import kotlinx.io.asSink
import kotlinx.io.asSource
import kotlinx.io.buffered
import kotlinx.coroutines.withTimeout
import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.time.Duration.Companion.seconds

// Runs the real Connector main in a child JVM and speaks MCP to it over its stdin and stdout.
class ConnectorProcess private constructor(
    private val process: Process,
    private val stderrFile: File,
    val client: Client,
) : AutoCloseable {
    // Nothing the Connector writes to stderr may carry a secret, a query or mail text, in any test.
    override fun close() {
        process.destroy()
        if (!process.waitFor(5, TimeUnit.SECONDS)) process.destroyForcibly().waitFor()
        val stderr = stderrFile.readText()
        stderrFile.delete()
        FORBIDDEN_IN_STDERR.filter { it in stderr }.let { leaked ->
            check(leaked.isEmpty()) { "Connector stderr contained: $leaked" }
        }
    }

    companion object {
        val FORBIDDEN_IN_STDERR =
            listOf(
                "fake-refresh-token",
                "fake-access-token",
                "fake-client-secret",
                "newer_than",
                "INV-0001",
                "PKG-42",
                "LEAK-MARKER",
                "Label_1",
                "Paid",
            )

        suspend fun start(
            google: FakeGoogle,
            env: Map<String, String> = emptyMap(),
        ): ConnectorProcess {
            val stderrFile = File.createTempFile("connector-stderr", ".log")
            val builder =
                ProcessBuilder(
                    File(System.getProperty("java.home"), "bin/java").path,
                    "-cp",
                    System.getProperty("java.class.path"),
                    "community.flock.personalassistant.connector.gmail.ConnectorMainKt",
                ).redirectError(ProcessBuilder.Redirect.to(stderrFile))
            builder.environment().clear()
            builder.environment() += mapOf(
                "GMAIL_CLIENT_ID" to "fake-client-id",
                "GMAIL_CLIENT_SECRET" to "fake-client-secret",
                "GMAIL_REFRESH_TOKEN" to "fake-refresh-token",
                "GMAIL_API_BASE_URL" to google.baseUrl,
                "GMAIL_OAUTH_BASE_URL" to google.baseUrl,
            ) + env
            val process = builder.start()
            val client = Client(clientInfo = Implementation(name = "test-client", version = "0"))
            try {
                withTimeout(30.seconds) {
                    client.connect(StdioClientTransport(process.inputStream.asSource().buffered(), process.outputStream.asSink().buffered()))
                }
            } catch (failed: Throwable) {
                process.destroyForcibly()
                throw failed
            }
            return ConnectorProcess(process, stderrFile, client)
        }
    }
}
