package community.flock.personalassistant.vault

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.time.Duration

class IdleTrackerTest : FunSpec() {
    private var now = 0L
    private fun tracker(timeout: Duration) = IdleTracker(timeout) { now }

    init {
        test("expires only after the timeout has passed without activity") {
            val idle = tracker(Duration.ofMinutes(15))

            now = Duration.ofMinutes(15).toNanos()
            idle.expired() shouldBe false
            now += 1
            idle.expired() shouldBe true
        }

        test("activity starts the timeout again") {
            val idle = tracker(Duration.ofMinutes(15))
            now = Duration.ofMinutes(10).toNanos()
            idle.touch()
            now = Duration.ofMinutes(20).toNanos()

            idle.expired() shouldBe false
        }

        test("a zero timeout never expires") {
            val idle = tracker(Duration.ZERO)
            now = Long.MAX_VALUE / 2

            idle.expired() shouldBe false
        }
    }
}
