package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.domain.hardware.Hardware
import org.springframework.boot.autoconfigure.condition.ConditionalOnProperty
import org.springframework.stereotype.Component

@Component
@ConditionalOnProperty("inference.engine", havingValue = "omlx", matchIfMissing = true)
class MacHardwareProbe : HardwareProbe {
    override fun detect(): Hardware? =
        runCommand("sysctl", "-n", "hw.memsize", "iogpu.wired_limit_mb", "machdep.cpu.brand_string")?.let(::parse)

    companion object {
        /** [sysctlOutput] has three lines: memory in bytes, the wired limit in MB (0 when unset) and the chip name. */
        fun parse(sysctlOutput: String): Hardware? {
            val (memory, wiredLimitMb, chip) = sysctlOutput.lines().map(String::trim).filter(String::isNotEmpty).takeIf { it.size == 3 } ?: return null
            return Hardware.appleSilicon(chip, memory.toLongOrNull() ?: return null, wiredLimitMb.toLongOrNull() ?: return null)
        }
    }
}
