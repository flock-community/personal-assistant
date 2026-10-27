package community.flock.personalassistant.adapter.inbound.web

import io.micrometer.observation.Observation
import io.micrometer.observation.ObservationHandler
import io.micrometer.observation.ObservationRegistry
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import org.springframework.context.event.ContextClosedEvent
import org.springframework.context.event.EventListener
import org.springframework.http.MediaType
import org.springframework.stereotype.Component
import org.springframework.web.bind.annotation.GetMapping
import org.springframework.web.bind.annotation.RestController
import org.springframework.web.servlet.mvc.method.annotation.SseEmitter
import java.io.IOException
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicLong

/**
 * Streams the start and the end of each step of the assistant (the `pa.` observations) to the live architecture in
 * the client's Sessions panel (docs/live-architecture.md). An event carries the step's name, identifiers, counts and
 * timings, and the type of a failure, never text (threat model, logging requirement 1). Nothing is kept: a client sees
 * the steps from the moment it connects.
 *
 * A step only queues its events: each client has its own sender, so a client that stops reading never holds up a
 * reply. A client that falls [QUEUED] events behind is dropped, and reconnects.
 */
@Component
class LiveTelemetry {
    private val watchers = CopyOnWriteArrayList<Watcher>()
    private val ids = AtomicLong()

    fun watch(): SseEmitter = Watcher().also { watchers += it }.emitter

    /**
     * The streams never end by themselves, and a graceful shutdown waits for open requests before beans are destroyed.
     * The context-closed event comes before that wait.
     */
    @EventListener(ContextClosedEvent::class)
    fun stop() {
        watchers.forEach(Watcher::close)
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
        watchers.forEach { it.offer(event) }
    }

    private inner class Watcher {
        val emitter = SseEmitter(0L)
        private val queue = ArrayBlockingQueue<Map<String, Any>>(QUEUED)
        private val sender = Thread.ofVirtual().name("telemetry-watcher").unstarted(::sendQueued)

        init {
            emitter.onCompletion(::close)
            emitter.onError { close() }
            queue.offer(mapOf("kind" to "hello", "at" to System.currentTimeMillis()))
            sender.start()
        }

        fun offer(event: Map<String, Any>) {
            if (!queue.offer(event)) close()
        }

        fun close() {
            if (!watchers.remove(this)) return
            sender.interrupt()
            emitter.complete()
        }

        private fun sendQueued() {
            try {
                while (true) emitter.send(SseEmitter.event().data(queue.take(), MediaType.APPLICATION_JSON))
            } catch (_: InterruptedException) {
                // Closed.
            } catch (_: IOException) {
                // The client went away.
                close()
            } catch (_: IllegalStateException) {
                // The emitter completed while an event was on its way.
                close()
            }
        }
    }

    private class Step(val id: Long, val startedNanos: Long)

    companion object {
        private const val PREFIX = "pa."
        private const val QUEUED = 256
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
