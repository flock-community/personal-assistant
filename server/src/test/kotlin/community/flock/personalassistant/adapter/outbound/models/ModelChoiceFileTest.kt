package community.flock.personalassistant.adapter.outbound.models

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.nio.file.Files
import java.nio.file.Path

class ModelChoiceFileTest : FunSpec({
    fun tempDir(): Path = Files.createTempDirectory("model-choice")

    test("it writes the name and a newline, as make does") {
        val file = tempDir().resolve(".model")

        ModelChoiceFile(file).save("Qwen3.8-27B-4bit")

        Files.readString(file) shouldBe "Qwen3.8-27B-4bit\n"
    }

    test("it replaces the earlier choice and leaves no temp file behind") {
        val dir = tempDir()
        val file = dir.resolve(".model")
        Files.writeString(file, "old\n")

        ModelChoiceFile(file).save("new")

        Files.readString(file) shouldBe "new\n"
        Files.list(dir).use { it.map { path -> path.fileName.toString() }.toList() } shouldBe listOf(".model")
    }

    test("without a path it refuses") {
        shouldThrow<IllegalStateException> { ModelChoiceFile(null).save("anything") }
    }
})
