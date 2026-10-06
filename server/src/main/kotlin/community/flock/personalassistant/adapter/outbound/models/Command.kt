package community.flock.personalassistant.adapter.outbound.models

import java.io.IOException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** Standard output of [command] when it exits with 0 within [timeout], else null (also when the program is missing). */
internal fun runCommand(vararg command: String, timeout: Duration = 5.seconds): String? =
    try {
        val process = ProcessBuilder(*command).redirectError(ProcessBuilder.Redirect.DISCARD).start()
        val output = CompletableFuture.supplyAsync { process.inputStream.bufferedReader().readText() }
        when {
            !process.waitFor(timeout.inWholeMilliseconds, TimeUnit.MILLISECONDS) -> {
                process.destroyForcibly()
                null
            }
            process.exitValue() != 0 -> null
            else -> output.get(timeout.inWholeMilliseconds, TimeUnit.MILLISECONDS)
        }
    } catch (_: IOException) {
        null
    } catch (_: ExecutionException) {
        null
    } catch (_: TimeoutException) {
        null
    } catch (_: InterruptedException) {
        Thread.currentThread().interrupt()
        null
    }
