package community.flock.personalassistant.connector.gmail

import io.modelcontextprotocol.kotlin.sdk.server.StdioServerTransport
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.runBlocking
import kotlinx.io.asSink
import kotlinx.io.asSource
import kotlinx.io.buffered
import kotlin.system.exitProcess

// Started by the backend, which talks to it over stdio. stdout carries the protocol; logs go to stderr.
fun main() {
    val env = System.getenv()
    val missing = ConnectorConfig.missing(env, ConnectorConfig.REQUIRED_FOR_SERVER)
    if (missing.isNotEmpty()) {
        System.err.println("missing environment variables: ${missing.joinToString()}")
        exitProcess(2)
    }
    val config = configOrExit(env)
    val http = HttpTransport()
    val gmail = GmailApi(config.gmailBaseUrl, AccessTokenSource(config, http), http)
    val server = GmailMcpServer(gmail).server

    runBlocking {
        val closed = CompletableDeferred<Unit>()
        val session = server.createSession(StdioServerTransport(System.`in`.asSource().buffered(), System.out.asSink().buffered()) {})
        session.onClose { closed.complete(Unit) }
        closed.await()
    }
}

internal fun configOrExit(env: Map<String, String>): ConnectorConfig =
    try {
        ConnectorConfig.fromEnv(env)
    } catch (invalid: IllegalArgumentException) {
        System.err.println(invalid.message)
        exitProcess(2)
    }
