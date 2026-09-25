package community.flock.personalassistant.adapter.inbound.web

import io.micrometer.observation.Observation
import io.micrometer.observation.ObservationHandler
import io.micrometer.observation.ObservationRegistry
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import org.springframework.http.MediaType
import org.springframework.stereotype.Component
import org.springframework.web.bind.annotation.GetMapping
import org.springframework.web.bind.annotation.RestController
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter
import java.io.IOException
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicLong

/**
 * Streams the start and the end of each step of the assistant (the `pa.` observations) to the live architecture page,
 * `/live.html` (docs/live-architecture.md). An event carries the step's name, identifiers, counts and timings, and the
 * type of a failure, never text (threat model, logging requirement 1). Nothing is kept: a page sees the steps from the
 * moment it connects.
 */
@Component
class LiveTelemetry {
    private val watchers = CopyOnWriteArrayList<SseEmitter>()
    private val ids = AtomicLong()

    fun watch(): SseEmitter {
        val emitter = SseEmitter(0L)
        emitter.onCompletion { watchers.remove(emitter) }
        emitter.onError { watchers.remove(emitter) }
        watchers += emitter
        send(emitter, mapOf("kind" to "hello", "at" to System.currentTimeMillis()))
        return emitter
    }

    /** Registered on the registry directly, not as a bean, so Spring Boot does not register it a second time. */
    val handler =
        object : ObservationHandler<Observation.Context> {
            override fun supportsContext(context: Observation.Context) = context.name?.startsWith(PREFIX) == true

            override fun onStart(context: Observation.Context) {
                val step = Step(ids.incrementAndGet(), System.nanoTime())
                context.put(Step::class.java, step)
                publish(context, step, "start", emptyMap())
            }

            override fun onStop(context: Observation.Context) {
                val step = context.get<Step>(Step::class.java) ?: return
                val ended =
                    buildMap<String, Any> {
                        put("tookMs", (System.nanoTime() - step.startedNanos) / 1_000_000)
                        context.error?.let { put("error", it.javaClass.simpleName) }
                    }
                publish(context, step, "stop", ended)
            }
        }

    private fun publish(context: Observation.Context, step: Step, kind: String, extra: Map<String, Any>) {
        if (watchers.isEmpty()) return
        val event =
            buildMap<String, Any> {
                put("kind", kind)
                put("id", step.id)
                context.parentObservation?.contextView?.get<Step>(Step::class.java)?.let { put("parent", it.id) }
                put("name", context.name.orEmpty().removePrefix(PREFIX))
                put("at", System.currentTimeMillis())
                put("keys", context.allKeyValues.associate { it.key to it.value })
                putAll(extra)
            }
        watchers.forEach { send(it, event) }
    }

    private fun send(emitter: SseEmitter, event: Map<String, Any>) {
        try {
            emitter.send(SseEmitter.event().data(event, MediaType.APPLICATION_JSON))
        } catch (_: IOException) {
            watchers.remove(emitter)
        } catch (_: IllegalStateException) {
            // The page went away while the step ran.
            watchers.remove(emitter)
        }
    }

    private class Step(val id: Long, val startedNanos: Long)

    companion object {
        private const val PREFIX = "pa."
    }
}

@Configuration
class TelemetryConfiguration {
    @Bean
    fun observationRegistry(live: LiveTelemetry): ObservationRegistry =
        ObservationRegistry.create().also { it.observationConfig().observationHandler(live.handler) }
}

@RestController
class TelemetryController(private val live: LiveTelemetry) {
    @GetMapping("/telemetry", produces = [MediaType.TEXT_EVENT_STREAM_VALUE])
    fun telemetry(): SseEmitter = live.watch()
}
