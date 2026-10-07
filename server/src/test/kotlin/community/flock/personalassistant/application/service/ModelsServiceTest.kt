package community.flock.personalassistant.application.service

import community.flock.personalassistant.adapter.outbound.models.JsonModelCatalog
import community.flock.personalassistant.adapter.outbound.models.ModelChoiceFile
import community.flock.personalassistant.adapter.outbound.models.ModelsProperties
import community.flock.personalassistant.application.port.outbound.HardwareProbe
import community.flock.personalassistant.application.port.outbound.ModelChoiceWriter
import community.flock.personalassistant.application.port.outbound.ModelFilesOnDisk
import community.flock.personalassistant.domain.hardware.Engine
import community.flock.personalassistant.domain.hardware.GIB
import community.flock.personalassistant.domain.hardware.Hardware
import community.flock.personalassistant.domain.hardware.Weights
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.types.shouldBeInstanceOf
import java.nio.file.Files
import java.util.concurrent.Executors

class ModelsServiceTest : FunSpec({
    val macStudio = Hardware.appleSilicon("Apple M4 Max", 36 * GIB, 0)

    class RecordingWriter(override val available: Boolean = true, private val failing: Boolean = false) : ModelChoiceWriter {
        val saved = mutableListOf<String>()

        override fun save(serveName: String) {
            check(!failing) { "disk full" }
            saved += serveName
        }
    }

    fun service(
        hardware: Hardware?,
        running: String,
        onDisk: Set<String> = emptySet(),
        engine: Engine = Engine.OMLX,
        writer: ModelChoiceWriter = RecordingWriter(),
        runningModel: RunningModel = RunningModel(running.ifBlank { null }),
    ): ModelsService {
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
            runningModel,
            writer,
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
            val writer = RecordingWriter()
            val service = service(macStudio, running = "gemma-4-12B-it-4bit", onDisk = setOf(fits), writer = writer)

            val report = service.switchTo(fits).shouldBeInstanceOf<SwitchResult.Switched>().report

            report.running shouldBe fits
            report.rows.single { it.running }.fit.weights.name shouldBe fits
            service.overview()!!.running shouldBe fits
            writer.saved shouldBe listOf(fits)
        }

        test("switching to the running model is allowed and writes nothing") {
            val writer = RecordingWriter()

            service(macStudio, running = fits, onDisk = emptySet(), writer = writer).switchTo(fits).shouldBeInstanceOf<SwitchResult.Switched>()

            writer.saved shouldBe emptyList()
        }

        test("a name outside the catalog is refused") {
            val writer = RecordingWriter()
            val service = service(macStudio, running = fits, onDisk = setOf(fits), writer = writer)

            refusal(service.switchTo("nope")) shouldBe SwitchRefusal.UNKNOWN_MODEL
            service.overview()!!.running shouldBe fits
            writer.saved shouldBe emptyList()
        }

        test("a model that is not on disk is refused") {
            val writer = RecordingWriter()

            refusal(service(macStudio, running = fits, writer = writer).switchTo("gemma-4-12B-it-4bit")) shouldBe SwitchRefusal.NOT_ON_DISK
            writer.saved shouldBe emptyList()
        }

        test("a model that is too tight is refused") {
            val writer = RecordingWriter()

            refusal(service(macStudio, running = fits, onDisk = setOf(tooLarge), writer = writer).switchTo(tooLarge)) shouldBe SwitchRefusal.TOO_LARGE
            writer.saved shouldBe emptyList()
        }

        test("a model that is both not on disk and too tight is refused as not on disk") {
            refusal(service(macStudio, running = fits).switchTo(tooLarge)) shouldBe SwitchRefusal.NOT_ON_DISK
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

        test("a failed save leaves the running model unchanged") {
            val runningModel = RunningModel("gemma-4-12B-it-4bit")
            val service = service(macStudio, running = "", onDisk = setOf(fits), writer = RecordingWriter(failing = true), runningModel = runningModel)

            shouldThrow<IllegalStateException> { service.switchTo(fits) }

            runningModel.name shouldBe "gemma-4-12B-it-4bit"
        }

        test("two concurrent switches leave the file and the running model on the same model") {
            val dir = Files.createTempDirectory("concurrent")
            val file = dir.resolve(".model")
            val runningModel = RunningModel("gemma-4-12B-it-4bit")
            val service =
                service(macStudio, running = "", onDisk = setOf(fits, "Qwen3.6-35B-A3B-4bit"), writer = ModelChoiceFile(file), runningModel = runningModel)

            repeat(50) {
                val pool = Executors.newFixedThreadPool(2)
                try {
                    listOf(fits, "Qwen3.6-35B-A3B-4bit").map { pool.submit { service.switchTo(it) } }.forEach { it.get() }
                } finally {
                    pool.shutdown()
                }
                Files.readString(file) shouldBe "${runningModel.name}\n"
            }
        }
    }

    context("whether the page may offer a switch") {
        test("it needs oMLX and somewhere to save the choice") {
            service(macStudio, running = "", writer = RecordingWriter(available = true)).overview()!!.switchable shouldBe true
            service(macStudio, running = "", writer = RecordingWriter(available = false)).overview()!!.switchable shouldBe false
        }
    }
})
