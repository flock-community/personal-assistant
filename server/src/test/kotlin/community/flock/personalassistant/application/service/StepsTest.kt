package community.flock.personalassistant.application.service

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import io.micrometer.observation.Observation
import io.micrometer.observation.ObservationHandler
import io.micrometer.observation.ObservationRegistry

/** The steps the live architecture lights (docs/live-architecture.md): a name, identifiers and counts, never text. */
class StepsTest : FunSpec({
    class Recorder : ObservationHandler<Observation.Context> {
        val stopped = mutableListOf<Observation.Context>()

        override fun supportsContext(context: Observation.Context) = true

        override fun onStop(context: Observation.Context) {
            stopped += context
        }
    }

    fun registry(recorder: Recorder) = ObservationRegistry.create().also { it.observationConfig().observationHandler(recorder) }

    test("a step is observed as pa.<name>, with the key values it was given and the counts its work added") {
        val recorder = Recorder()

        val result = registry(recorder).step("recall", "session" to "s1", "absent" to null) { step -> 42.also { step.count("recalled", 3) } }

        result shouldBe 42
        val context = recorder.stopped.single()
        context.name shouldBe "pa.recall"
        context.allKeyValues.associate { it.key to it.value } shouldBe mapOf("session" to "s1", "recalled" to "3")
    }

    test("a step that throws records the failure and lets it through") {
        val recorder = Recorder()

        shouldThrow<IllegalStateException> { registry(recorder).step("model.reply") { error("down") } }

        recorder.stopped.single().error!!.javaClass shouldBe IllegalStateException::class.java
    }

    test("a step inside another one has it as its parent") {
        val recorder = Recorder()
        val registry = registry(recorder)

        registry.step("turn") { registry.step("context.assemble") { } }

        recorder.stopped.map { it.name } shouldContainExactly listOf("pa.context.assemble", "pa.turn")
        recorder.stopped.first().parentObservation?.contextView?.name shouldBe "pa.turn"
    }
})
