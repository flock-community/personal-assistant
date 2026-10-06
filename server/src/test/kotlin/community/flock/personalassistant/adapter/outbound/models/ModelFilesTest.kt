package community.flock.personalassistant.adapter.outbound.models

import community.flock.personalassistant.domain.hardware.Weights
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.createDirectories
import kotlin.io.path.createFile

class ModelFilesTest : FunSpec({
    val root = Files.createTempDirectory("model-files-test")
    val modelDir = root.resolve("models").createDirectories()
    val hub = root.resolve("hub").createDirectories()
    val files = ModelFiles(modelDir, hub)

    afterSpec { root.toFile().deleteRecursively() }

    test("an MLX model with a config.json is present") {
        modelDir.resolve("with-config").createDirectories().resolve("config.json").createFile()

        files.present(Weights(1, "with-config", "org/with-config", null, 1)) shouldBe true
    }

    test("a model directory without a config.json is not present") {
        modelDir.resolve("empty").createDirectories()

        files.present(Weights(1, "empty", "org/empty", null, 1)) shouldBe false
    }

    test("a GGUF file in a Hugging Face cache snapshot is present") {
        hub.resolve("models--org--gguf-repo").resolve("snapshots").resolve("abc123").createDirectories().resolve("m.gguf").createFile()

        files.present(Weights(1, "m", "org/gguf-repo", "m.gguf", 1)) shouldBe true
        files.present(Weights(1, "m", "org/gguf-repo", "other.gguf", 1)) shouldBe false
    }

    test("a blank HF_HUB_CACHE counts as unset") {
        ModelFiles.huggingFaceHub(" ", "/hf", "/home/me") shouldBe Path.of("/hf", "hub")
        ModelFiles.huggingFaceHub("", null, "/home/me") shouldBe Path.of("/home/me", ".cache", "huggingface", "hub")
        ModelFiles.huggingFaceHub("/cache", "/hf", "/home/me") shouldBe Path.of("/cache")
    }
})
