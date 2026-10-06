package community.flock.personalassistant.domain.hardware

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe

class ModelFitTest : FunSpec({
    fun model(
        name: String,
        paramsB: Double,
        activeParamsB: Double,
        kvLayers: List<KvLayers>,
        mlx: Pair<Int, Long>?,
        gguf: Pair<Int, Long>?,
    ) = CatalogModel(
        name, "license", paramsB, activeParamsB, kvLayers,
        mlx?.let { (rank, size) -> Weights(rank, "$name-mlx", "repo/$name", null, size) },
        gguf?.let { (rank, size) -> Weights(rank, "$name-gguf", "repo/$name", "$name.gguf", size) },
    )

    val catalog = listOf(
        model("Qwen3.8-Flash-Next", 125.0, 6.0, listOf(KvLayers(12, 2, 256)), 1 to 111546650177, null),
        model("Qwen3.8-27B", 27.8, 27.8, listOf(KvLayers(16, 4, 256)), 2 to 16081488731, 2 to 16464440224),
        model(
            "Gemma 4 31B", 30.7, 30.7,
            listOf(KvLayers(10, 4, 512), KvLayers(50, 16, 256, window = 1024)), 3 to 18444419448, 3 to 18323733440,
        ),
        model(
            "Gemma 4 26B-A4B", 25.2, 3.8,
            listOf(KvLayers(5, 2, 512), KvLayers(25, 8, 256, window = 1024)), 4 to 15373586252, 4 to 16947541728,
        ),
        model(
            "Gemma 4 12B", 11.95, 11.95,
            listOf(KvLayers(8, 1, 512), KvLayers(40, 8, 256, window = 1024)), 5 to 6773371194, 5 to 7121861440,
        ),
    )

    fun List<ModelFit>.named(name: String) = single { it.model.name == name }

    test("a 36 GB M4 Max recommends Qwen3.8-27B and cannot hold Flash-Next") {
        val hardware = Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 0)

        val rows = ModelFits.of(catalog, hardware, Engine.OMLX, 16000)

        hardware.gpuBudgetBytes shouldBe 27 * GIB
        rows.single { it.recommended }.model.name shouldBe "Qwen3.8-27B"
        rows.named("Qwen3.8-Flash-Next").label shouldBe FitLabel.TOO_TIGHT
        rows.named("Qwen3.8-27B").label shouldBe FitLabel.PERFECT
        rows.none { it.expertsOnCpu } shouldBe true
    }

    test("an RTX 4070 with 12 GB recommends Gemma 4 26B-A4B with its experts on the CPU") {
        val hardware = Hardware("NVIDIA GeForce RTX 4070", 32 * GIB, 12282L shl 20)

        val rows = ModelFits.of(catalog, hardware, Engine.LLAMA_CPP, 32768)

        rows.size shouldBe 4
        val recommended = rows.single { it.recommended }
        recommended.model.name shouldBe "Gemma 4 26B-A4B"
        recommended.expertsOnCpu shouldBe true
        recommended.label shouldBe FitLabel.PERFECT
        rows.named("Qwen3.8-27B").label shouldBe FitLabel.TOO_TIGHT
        rows.named("Gemma 4 31B").label shouldBe FitLabel.TOO_TIGHT
        rows.named("Gemma 4 12B").label shouldBe FitLabel.GOOD
    }

    test("an RTX 4070 with 12 GB on the Linux top five recommends the Gemma 4 26B-A4B QAT with its experts on the CPU") {
        val linuxCatalog = listOf(
            model("Qwen3.8-27B", 27.8, 27.8, listOf(KvLayers(16, 4, 256)), 2 to 16081488731, 1 to 16464440224),
            model(
                "Gemma 4 26B-A4B", 25.2, 3.8,
                listOf(KvLayers(5, 2, 512), KvLayers(25, 8, 256, window = 1024)), 4 to 15373586252, 2 to 14249047104,
            ),
            model("Qwen3.6-35B-A3B", 35.0, 3.0, listOf(KvLayers(10, 2, 256)), 5 to 20429166969, 3 to 22134528992),
            model(
                "Gemma 4 12B", 11.95, 11.95,
                listOf(KvLayers(8, 1, 512), KvLayers(40, 8, 256, window = 1024)), 6 to 6773371194, 4 to 6716356800,
            ),
            model(
                "Gemma 4 E4B", 8.0, 8.0,
                listOf(KvLayers(7, 2, 512), KvLayers(35, 2, 256, window = 512)), null, 5 to 4215695776,
            ),
        )
        val hardware = Hardware("NVIDIA GeForce RTX 4070", 32 * GIB, 12282L shl 20)

        val rows = ModelFits.of(linuxCatalog, hardware, Engine.LLAMA_CPP, 32768)

        rows.map { it.model.name } shouldBe listOf("Qwen3.8-27B", "Gemma 4 26B-A4B", "Qwen3.6-35B-A3B", "Gemma 4 12B", "Gemma 4 E4B")
        rows.map { it.label } shouldBe listOf(FitLabel.TOO_TIGHT, FitLabel.PERFECT, FitLabel.PERFECT, FitLabel.GOOD, FitLabel.PERFECT)
        rows.map { it.expertsOnCpu } shouldBe listOf(false, true, true, false, false)
        rows.map { it.recommended } shouldBe listOf(false, true, false, false, false)
    }

    test("a MoE model whose experts exceed system RAM minus 4 GB is too tight even with experts on the CPU") {
        val huge = listOf(model("Huge MoE", 100.0, 6.0, listOf(KvLayers(10, 2, 128)), null, 1 to 60 * GIB))
        val hardware = Hardware("GPU", 32 * GIB, 12 * GIB)

        val row = ModelFits.of(huge, hardware, Engine.LLAMA_CPP, 8192).single()

        row.expertsOnCpu shouldBe true
        row.label shouldBe FitLabel.TOO_TIGHT
    }

    test("a MoE model that fits in VRAM whole keeps its experts on the GPU") {
        val small = listOf(model("Small MoE", 20.0, 3.0, listOf(KvLayers(10, 2, 128)), null, 1 to 5 * GIB))
        val hardware = Hardware("GPU", 32 * GIB, 12 * GIB)

        val row = ModelFits.of(small, hardware, Engine.LLAMA_CPP, 8192).single()

        row.expertsOnCpu shouldBe false
        row.label shouldBe FitLabel.PERFECT
    }

    test("the share of unified memory the GPU may wire grows with the memory") {
        Hardware.appleSilicon("Apple M1", 16 * GIB, 0).gpuBudgetBytes shouldBe 16 * GIB * 67 / 100
        Hardware.appleSilicon("Apple M4 Pro", 64 * GIB, 0).gpuBudgetBytes shouldBe 64 * GIB * 3 / 4
        Hardware.appleSilicon("Apple M3 Ultra", 128 * GIB, 0).gpuBudgetBytes shouldBe 128 * GIB * 4 / 5
    }

    test("a set wired limit replaces the share of memory") {
        Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 32768).gpuBudgetBytes shouldBe 32 * GIB
    }

    test("a sliding-window layer counts at most its window") {
        val windowed = listOf(model("Windowed", 10.0, 10.0, listOf(KvLayers(10, 4, 256, window = 1024)), 1 to GIB, null))
        val hardware = Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 0)

        val short = ModelFits.of(windowed, hardware, Engine.OMLX, 1024).single().neededBytes
        val long = ModelFits.of(windowed, hardware, Engine.OMLX, 32768).single().neededBytes

        long shouldBe short
    }

    test("nothing is recommended when nothing fits") {
        val rows = ModelFits.of(catalog, Hardware.appleSilicon("Apple M1", 8 * GIB, 0), Engine.OMLX, 16000)

        rows.all { it.label == FitLabel.TOO_TIGHT } shouldBe true
        rows.none { it.recommended } shouldBe true
    }
})
