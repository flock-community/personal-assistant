package community.flock.personalassistant.application.service

import community.flock.personalassistant.adapter.outbound.models.JsonModelCatalog
import community.flock.personalassistant.adapter.outbound.models.ModelsProperties
import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.port.outbound.ModelChoiceWriter
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Engine
import community.flock.personalassistant.domain.hardware.GIB
import community.flock.personalassistant.domain.hardware.Hardware
import community.flock.personalassistant.domain.hardware.Weights
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.types.shouldBeInstanceOf

class ModelsServiceTest : FunSpec({
    val macStudio = Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 0)

    val saved = mutableListOf<String>()

    beforeTest { saved.clear() }

    fun service(hardware: Hardware?, running: String, onDisk: Set<String> = emptySet(), engine: Engine = Engine.OMLX): ModelsService {
        val properties = ModelsProperties(catalog = "../models.json", modelDir = "", contextTokens = 16000, running = running)
        return ModelsService(
            JsonModelCatalog(properties),
            object : HardwareProbe {
                override fun detect() = hardware
            },
            object : ModelFilesOnDisk {
                override fun present(weights: Weights) = weights.name in onDisk
            },
            ModelServing(engine, properties.contextTokens),
            RunningModel(running.ifBlank { null }),
            object : ModelChoiceWriter {
                override fun save(serveName: String) {
                    saved += serveName
                }
            },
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

    test("only oMLX is switchable") {
        service(macStudio, running = "").overview()!!.switchable shouldBe true
        service(macStudio, running = "", engine = Engine.LLAMA_CPP).overview()!!.switchable shouldBe false
    }

    test("a blank running property is no running model") {
        service(macStudio, running = "").overview()!!.running.shouldBeNull()
    }

    context("switching") {
        val fits = "Qwen3.8-27B-4bit"
        val tooLarge = "Qwen3.8-Flash-Next-4bit"

        fun refusal(result: SwitchResult) = result.shouldBeInstanceOf<SwitchResult.Refused>().reason

        test("a catalog model on disk that fits becomes the running model and is saved") {
            val service = service(macStudio, running = "gemma-4-12B-it-4bit", onDisk = setOf(fits))

            val report = service.switchTo(fits).shouldBeInstanceOf<SwitchResult.Switched>().report

            report.running shouldBe fits
            report.rows.single { it.running }.fit.weights.name shouldBe fits
            service.overview()!!.running shouldBe fits
            saved shouldBe listOf(fits)
        }

        test("switching to the running model is allowed") {
            service(macStudio, running = fits, onDisk = setOf(fits)).switchTo(fits).shouldBeInstanceOf<SwitchResult.Switched>()
        }

        test("a name outside the catalog is refused") {
            val service = service(macStudio, running = fits, onDisk = setOf(fits))

            refusal(service.switchTo("nope")) shouldBe SwitchRefusal.UNKNOWN_MODEL
            service.overview()!!.running shouldBe fits
            saved shouldBe emptyList()
        }

        test("a model that is not on disk is refused") {
            refusal(service(macStudio, running = fits).switchTo("gemma-4-12B-it-4bit")) shouldBe SwitchRefusal.NOT_ON_DISK
            saved shouldBe emptyList()
        }

        test("a model that is too tight is refused") {
            refusal(service(macStudio, running = fits, onDisk = setOf(tooLarge)).switchTo(tooLarge)) shouldBe SwitchRefusal.TOO_LARGE
            saved shouldBe emptyList()
        }

        test("llama.cpp is refused") {
            refusal(service(macStudio, running = fits, onDisk = setOf(fits), engine = Engine.LLAMA_CPP).switchTo(fits)) shouldBe SwitchRefusal.NOT_SUPPORTED
        }

        test("a name outside the catalog is refused before the hardware is read") {
            refusal(service(null, running = fits).switchTo("nope")) shouldBe SwitchRefusal.UNKNOWN_MODEL
        }

        test("without readable hardware it is refused") {
            refusal(service(null, running = fits, onDisk = setOf(fits)).switchTo(fits)) shouldBe SwitchRefusal.HARDWARE_UNKNOWN
        }
    }
})
