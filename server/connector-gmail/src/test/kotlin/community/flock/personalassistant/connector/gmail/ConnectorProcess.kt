package community.flock.personalassistant.connector.gmail

import io.modelcontextprotocol.kotlin.sdk.client.Client
import io.modelcontextprotocol.kotlin.sdk.client.StdioClientTransport
import io.modelcontextprotocol.kotlin.sdk.types.Implementation
import kotlinx.io.asSink
import kotlinx.io.asSource
import kotlinx.io.buffered
import java.io.File

// Runs the real Connector main in a child JVM and speaks MCP to it over its stdin and stdout.
class ConnectorProcess private constructor(
    private val process: Process,
    val client: Client,
) : AutoCloseable {
    override fun close() {
        process.destroy()
        process.waitFor()
    }

    companion object {
        suspend fun start(
            google: FakeGoogle,
            env: Map<String, String> = emptyMap(),
        ): ConnectorProcess {
            val builder =
                ProcessBuilder(
                    File(System.getProperty("java.home"), "bin/java").path,
                    "-cp",
                    System.getProperty("java.class.path"),
                    "community.flock.personalassistant.connector.gmail.ConnectorMainKt",
                ).redirectError(ProcessBuilder.Redirect.DISCARD)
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
            client.connect(StdioClientTransport(process.inputStream.asSource().buffered(), process.outputStream.asSink().buffered()))
            return ConnectorProcess(process, client)
        }
    }
}
