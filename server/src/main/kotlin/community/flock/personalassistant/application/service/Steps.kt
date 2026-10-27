package community.flock.personalassistant.application.service

import io.micrometer.observation.Observation
import io.micrometer.observation.ObservationRegistry

/**
 * Runs the [work] as one observed step of the assistant, named `pa.<name>`. The live architecture in the Sessions panel
 * lights the arrow of the step while it runs (docs/live-architecture.md). Key values hold identifiers and counts only,
 * never text (threat model, logging requirement 1); the [work] adds the counts it knows only at the end.
 */
internal fun <T> ObservationRegistry.step(name: String, vararg keyValues: Pair<String, Any?>, work: (Observation) -> T): T {
    val observation = Observation.createNotStarted("pa.$name", this)
    keyValues.forEach { (key, value) -> if (value != null) observation.highCardinalityKeyValue(key, value.toString()) }
    observation.start()
    return try {
        observation.openScope().use { work(observation) }
    } catch (e: Throwable) {
        observation.error(e)
        throw e
    } finally {
        observation.stop()
    }
}

internal fun Observation.count(key: String, value: Int) {
    highCardinalityKeyValue(key, value.toString())
}
