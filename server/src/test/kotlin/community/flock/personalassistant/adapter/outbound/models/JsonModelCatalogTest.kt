package community.flock.personalassistant.adapter.outbound.models

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class JsonModelCatalogTest : FunSpec({
    // Gradle runs tests in server/, the repo's models.json is one level up.
    val catalog = JsonModelCatalog(ModelsProperties(catalog = "../models.json", modelDir = "", contextTokens = 0)).all()

    test("reads the six catalog models in the repo's models.json") {
        catalog.size shouldBe 6
        catalog.map { it.rank }.sorted() shouldBe listOf(1, 2, 3, 4, 5, 6)
    }

    test("a model without a GGUF form has none") {
        val flash = catalog.single { it.rank == 1 }
        flash.name shouldBe "Qwen3.8-Flash-Next"
        flash.gguf.shouldBeNull()
        flash.mlx?.sizeBytes shouldBe 111546650177
    }

    test("Gemma 4 31B has a global and a sliding-window layer group") {
        val gemma = catalog.single { it.name == "Gemma 4 31B" }
        gemma.kvLayers.size shouldBe 2
        gemma.kvLayers[0].window.shouldBeNull()
        gemma.kvLayers[1].window shouldBe 1024
        gemma.gguf?.file shouldBe "gemma-4-31B-it-Q4_K_M.gguf"
    }
})
