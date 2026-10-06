package community.flock.personalassistant.adapter.outbound.models

import java.io.IOException
import java.util.concurrent.TimeUnit

/** Standard output of [command] when it exits with 0 within 5 seconds, else null (also when the program is missing). */
fun run(vararg command: String): String? =
    try {
        val process = ProcessBuilder(*command).start()
        val output = process.inputStream.bufferedReader().readText()
        if (process.waitFor(5, TimeUnit.SECONDS) && process.exitValue() == 0) output else null
    } catch (_: IOException) {
        null
    }
