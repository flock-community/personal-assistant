package community.flock.personalassistant

import android.os.Handler
import android.os.Looper

/** What the recorder is doing, for the one screen that shows it. Changes arrive on the main thread. */
object Recording {
    sealed interface State {
        data object Idle : State

        /** [startedAt] is on the clock of `SystemClock.elapsedRealtime`. */
        data class Active(val startedAt: Long) : State

        /** The phone transcribes the voice note it just saved (ADR 0035). */
        data object Transcribing : State

        data object Saved : State

        data object Discarded : State

        data object Failed : State
    }

    private val main = Handler(Looper.getMainLooper())
    private val listeners = mutableSetOf<() -> Unit>()

    @Volatile
    var state: State = State.Idle
        private set

    val active: Boolean get() = state is State.Active

    fun set(next: State) {
        state = next
        queueChanged()
    }

    /** The screen also counts the voice notes that wait, so it is told when one is sent. */
    fun queueChanged() {
        main.post { listeners.toList().forEach { it() } }
    }

    fun listen(listener: () -> Unit) {
        listeners += listener
    }

    fun unlisten(listener: () -> Unit) {
        listeners -= listener
    }
}
