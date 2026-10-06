package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.domain.hardware.Hardware
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.stereotype.Component
import java.io.IOException
import java.nio.file.Files
import java.nio.file.Path

@Component
@ConditionalOnProperty("inference.engine", havingValue = "llama-cpp")
class NvidiaHardwareProbe : HardwareProbe {
    override fun detect(): Hardware? {
        val nvidiaSmi = runCommand("nvidia-smi", "--query-gpu=name,memory.total", "--format=csv,noheader,nounits") ?: return null
        val meminfo =
            try {
                Files.readString(Path.of("/proc/meminfo"))
            } catch (_: IOException) {
                return null
            }
        return parse(nvidiaSmi, meminfo)
    }

    companion object {
        private val memTotal = Regex("""^MemTotal:\s+(\d+) kB""", RegexOption.MULTILINE)

        /** [nvidiaSmi] is `name, memory in MiB` per GPU, of which the first counts; [meminfo] is /proc/meminfo (kB are KiB). */
        fun parse(nvidiaSmi: String, meminfo: String): Hardware? {
            val gpu = nvidiaSmi.lines().firstOrNull { it.isNotBlank() }?.takeIf { it.contains(",") } ?: return null
            val vramMiB = gpu.substringAfterLast(",").trim().toLongOrNull() ?: return null
            val memoryKiB = memTotal.find(meminfo)?.groupValues?.get(1)?.toLongOrNull() ?: return null
            return Hardware(gpu.substringBeforeLast(",").trim(), memoryKiB * 1024, vramMiB shl 20)
        }
    }
}
