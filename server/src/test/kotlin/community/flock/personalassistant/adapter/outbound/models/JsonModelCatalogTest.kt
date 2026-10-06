package community.flock.personalassistant.adapter.outbound.models

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class JsonModelCatalogTest : FunSpec({
    // Gradle runs tests in server/, the repo's models.json is one level up.
    val catalog = JsonModelCatalog(ModelsProperties(catalog = "../models.json", modelDir = "", contextTokens = 0)).all()

    test("reads the seven catalog models in the repo's models.json") {
        catalog.size shouldBe 7
    }

    test("the six MLX models and the five GGUF models each have their own ranks") {
        catalog.mapNotNull { it.mlx?.rank }.sorted() shouldBe listOf(1, 2, 3, 4, 5, 6)
        catalog.mapNotNull { it.gguf?.rank }.sorted() shouldBe listOf(1, 2, 3, 4, 5)
    }

    test("a model without a GGUF form has none") {
        val flash = catalog.single { it.name == "Qwen3.8-Flash-Next" }
        flash.gguf.shouldBeNull()
        flash.mlx?.rank shouldBe 1
        flash.mlx?.sizeBytes shouldBe 111546650177
    }

    test("a Linux-only model has no MLX form") {
        val e4b = catalog.single { it.name == "Gemma 4 E4B" }
        e4b.mlx.shouldBeNull()
        e4b.gguf?.rank shouldBe 5
        e4b.gguf?.file shouldBe "gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf"
    }

    test("the Gemma 4 26B-A4B ranks differently per format") {
        val gemma = catalog.single { it.name == "Gemma 4 26B-A4B" }
        gemma.mlx?.rank shouldBe 4
        gemma.gguf?.rank shouldBe 2
        gemma.gguf?.repo shouldBe "unsloth/gemma-4-26B-A4B-it-qat-GGUF"
    }

    test("Gemma 4 31B has a global and a sliding-window layer group") {
        val gemma = catalog.single { it.name == "Gemma 4 31B" }
        gemma.kvLayers.size shouldBe 2
        gemma.kvLayers[0].window.shouldBeNull()
        gemma.kvLayers[1].window shouldBe 1024
        gemma.mlx?.repo shouldBe "mlx-community/gemma-4-31b-it-4bit"
    }
})
