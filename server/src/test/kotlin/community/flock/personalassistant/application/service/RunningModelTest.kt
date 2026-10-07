package community.flock.personalassistant.application.service

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe

class RunningModelTest : FunSpec({
    test("it starts with the initial model") {
        RunningModel("a").name shouldBe "a"
    }

    test("it can start without a model") {
        RunningModel(null).name.shouldBeNull()
    }

    test("switching replaces the model") {
        val running = RunningModel("a")

        running.switchTo("b")

        running.name shouldBe "b"
    }
})
