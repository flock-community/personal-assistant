package community.flock.personalassistant.adapter.outbound.connector.gmail

import io.modelcontextprotocol.kotlin.sdk.client.Client
import io.modelcontextprotocol.kotlin.sdk.client.StdioClientTransport
import io.modelcontextprotocol.kotlin.sdk.types.CallToolRequest
import io.modelcontextprotocol.kotlin.sdk.types.CallToolRequestParams
import io.modelcontextprotocol.kotlin.sdk.types.CallToolResult
import io.modelcontextprotocol.kotlin.sdk.types.Implementation
import jakarta.annotation.PreDestroy
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.io.asSink
import kotlinx.io.asSource
import kotlinx.io.buffered
import kotlinx.serialization.json.JsonObject
import org.slf4j.LoggerFactory
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** A call to the Connector process failed. The message is fixed text: what the Connector or the service said can be Personal Data. */
class ConnectorCallFailed(message: String) : RuntimeException(message)

/**
 * The Connector child process and the MCP client that speaks to it over its stdin and stdout (ADR 0022). It starts at
 * the first call. A process that died is started again once for the call that finds it dead. The process gets only
 * [environment]: no secret reaches it by inheritance. Threat model, logging requirement 1: logs name the tool, the
 * outcome and the duration, never arguments or content.
 */
class ConnectorProcess(
    private val command: List<String>,
    private val environment: Map<String, String>,
    private val callTimeout: Duration = 30.seconds,
) {
    private class Running(val process: Process, val client: Client)

    private val log = LoggerFactory.getLogger(javaClass)
    private val lock = ReentrantLock()
    private var running: Running? = null

    fun callTool(tool: String, arguments: JsonObject): CallToolResult {
        val client = lock.withLock { ensureRunning().client }
        return try {
            runBlocking { withTimeout(callTimeout) { client.callTool(CallToolRequest(CallToolRequestParams(name = tool, arguments = arguments))) } }
        } catch (e: TimeoutCancellationException) {
            // A Connector that does not answer is stopped, so the next call starts a fresh one.
            discard(client)
            throw ConnectorCallFailed("The Connector did not answer in time")
        } catch (e: Exception) {
            throw ConnectorCallFailed("The Connector did not answer: ${e.javaClass.simpleName}")
        }
    }

    @PreDestroy
    fun stop() {
        lock.withLock {
            val current = running ?: return
            running = null
            runBlocking { runCatching { current.client.close() } }
            current.process.destroy()
            if (!current.process.waitFor(5, TimeUnit.SECONDS)) current.process.destroyForcibly()
        }
    }

    private fun discard(client: Client) {
        lock.withLock {
            val current = running?.takeIf { it.client === client } ?: return
            running = null
            current.process.destroyForcibly()
            runBlocking { runCatching { withTimeout(5.seconds) { client.close() } } }
        }
    }

    private fun ensureRunning(): Running {
        val current = running
        if (current != null && current.process.isAlive) return current
        val restart = current != null
        current?.process?.destroyForcibly()
        return start().also {
            running = it
            log.info(if (restart) "connector process restarted" else "connector process started")
        }
    }

    private fun start(): Running {
        val builder = ProcessBuilder(command).redirectError(ProcessBuilder.Redirect.DISCARD)
        builder.environment().clear()
        builder.environment() += environment
        val process =
            try {
                builder.start()
            } catch (e: java.io.IOException) {
                throw ConnectorCallFailed("The Connector process did not start")
            }
        val client = Client(clientInfo = Implementation(name = "personal-assistant", version = "0.1.0"))
        try {
            runBlocking {
                withTimeout(START_TIMEOUT) {
                    client.connect(StdioClientTransport(process.inputStream.asSource().buffered(), process.outputStream.asSink().buffered()))
                }
            }
        } catch (e: Exception) {
            process.destroyForcibly()
            throw ConnectorCallFailed("The Connector process did not answer its handshake")
        }
        return Running(process, client)
    }

    private companion object {
        val START_TIMEOUT = 30.seconds
    }
}
