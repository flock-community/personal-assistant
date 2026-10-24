package community.flock.personalassistant.vault

import java.time.Duration

/** When the backend last did something for a user. A zero [timeout] never expires. */
class IdleTracker(val timeout: Duration, private val nanoTime: () -> Long = System::nanoTime) {
    @Volatile
    private var last = nanoTime()

    fun touch() {
        last = nanoTime()
    }

    fun expired(): Boolean = !timeout.isZero && nanoTime() - last > timeout.toNanos()
}
