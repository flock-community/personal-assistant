package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.domain.hardware.GIB
import community.flock.personalassistant.domain.hardware.Hardware
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class HardwareProbeParsingTest : FunSpec({
    test("sysctl output of a 36 GB M4 Max gives 27 GB of GPU budget") {
        MacHardwareProbe.parse("38654705664\n0\nApple M4 Max\n") shouldBe Hardware("Apple M4 Max", 36 * GIB, 27 * GIB)
    }

    test("a set wired limit is the GPU budget") {
        MacHardwareProbe.parse("38654705664\n32768\nApple M4 Max\n")?.gpuBudgetBytes shouldBe 32 * GIB
    }

    test("nvidia-smi and meminfo of an RTX 4070 give its VRAM as the budget and the system RAM as memory") {
        val hardware =
            NvidiaHardwareProbe.parse(
                nvidiaSmi = "NVIDIA GeForce RTX 4070, 12282\n",
                meminfo = "MemTotal:       32768000 kB\nMemFree:         1000 kB\n",
            )

        hardware shouldBe Hardware("NVIDIA GeForce RTX 4070", 32768000L * 1024, 12282L shl 20)
    }

    test("only the first GPU counts") {
        NvidiaHardwareProbe.parse("GPU A, 8000\nGPU B, 24000\n", "MemTotal: 1024 kB")?.description shouldBe "GPU A"
    }

    test("a comma in the GPU name stays in the name") {
        NvidiaHardwareProbe.parse("NVIDIA RTX, Ada Edition, 16376\n", "MemTotal: 1024 kB")?.description shouldBe "NVIDIA RTX, Ada Edition"
    }

    test("unreadable output gives no hardware") {
        MacHardwareProbe.parse("garbage").shouldBeNull()
        NvidiaHardwareProbe.parse("", "MemTotal: 1024 kB").shouldBeNull()
        NvidiaHardwareProbe.parse("GPU A, 8000", "nothing useful").shouldBeNull()
    }
})
