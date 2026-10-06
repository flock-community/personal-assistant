package community.flock.personalassistant.adapter.outbound.models

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.measureTimedValue

class CommandTest : FunSpec({
    test("a command that exits with 0 returns its output") {
        runCommand("echo", "hello") shouldBe "hello\n"
    }

    test("a command that outlasts the timeout returns null at once") {
        val (output, elapsed) = measureTimedValue { runCommand("sleep", "10", timeout = 200.milliseconds) }

        output.shouldBeNull()
        (elapsed < 3_000.milliseconds) shouldBe true
    }

    test("a non-zero exit returns null") {
        runCommand("false").shouldBeNull()
    }

    test("a missing program returns null") {
        runCommand("no-such-program-for-models-test").shouldBeNull()
    }
})
