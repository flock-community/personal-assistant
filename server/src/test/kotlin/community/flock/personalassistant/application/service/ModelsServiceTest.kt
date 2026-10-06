package community.flock.personalassistant.application.service

import community.flock.personalassistant.adapter.outbound.models.JsonModelCatalog
import community.flock.personalassistant.adapter.outbound.models.ModelsProperties
import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Engine
import community.flock.personalassistant.domain.hardware.GIB
import community.flock.personalassistant.domain.hardware.Hardware
import community.flock.personalassistant.domain.hardware.Weights
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class ModelsServiceTest : FunSpec({
    val macStudio = Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 0)

    fun service(hardware: Hardware?, running: String, onDisk: Set<String> = emptySet()): ModelsService {
        val properties = ModelsProperties(catalog = "../models.json", modelDir = "", contextTokens = 16000, running = running)
        return ModelsService(
            JsonModelCatalog(properties),
            object : HardwareProbe {
                override fun detect() = hardware
            },
            object : ModelFilesOnDisk {
                override fun present(weights: Weights) = weights.name in onDisk
            },
            ModelServing(Engine.OMLX, properties.contextTokens, running.ifBlank { null }),
        )
    }

    test("without readable hardware there is no overview") {
        service(null, running = "").overview().shouldBeNull()
    }

    test("a model on disk and running is marked as both, the others as neither") {
        val report = service(macStudio, running = "Qwen3.8-27B-4bit", onDisk = setOf("Qwen3.8-27B-4bit")).overview()!!

        report.running shouldBe "Qwen3.8-27B-4bit"
        report.rows.size shouldBe 6
        val row = report.rows.single { it.fit.weights.name == "Qwen3.8-27B-4bit" }
        row.onDisk shouldBe true
        row.running shouldBe true
        report.rows.filter { it !== row }.none { it.onDisk || it.running } shouldBe true
    }

    test("a running model outside the catalog is reported and no row is running") {
        val report = service(macStudio, running = "Some-Other-Model-4bit").overview()!!

        report.running shouldBe "Some-Other-Model-4bit"
        report.rows.none { it.running } shouldBe true
    }

    test("a blank running property is no running model") {
        service(macStudio, running = "").overview()!!.running.shouldBeNull()
    }
})
