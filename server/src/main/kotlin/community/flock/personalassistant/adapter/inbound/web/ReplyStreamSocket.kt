package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.channel.ReplyStream
import community.flock.personalassistant.api.model.ReplyEvent
import community.flock.personalassistant.api.model.ReplyEventKind
import community.flock.personalassistant.application.port.outbound.ReplyStats
import community.flock.personalassistant.application.port.outbound.ReplyStreams
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import community.flock.wirespec.kotlin.Wirespec
import org.slf4j.LoggerFactory
import org.springframework.boot.context.properties.bind.Bindable
import org.springframework.boot.context.properties.bind.Binder
import org.springframework.context.annotation.Configuration
import org.springframework.core.env.Environment
import org.springframework.stereotype.Component
import org.springframework.web.socket.CloseStatus
import org.springframework.web.socket.TextMessage
import org.springframework.web.socket.WebSocketSession
import org.springframework.web.socket.config.annotation.EnableWebSocket
import org.springframework.web.socket.config.annotation.WebSocketConfigurer
import org.springframework.web.socket.config.annotation.WebSocketHandlerRegistry
import org.springframework.web.socket.handler.TextWebSocketHandler
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.atomic.AtomicInteger
import kotlin.reflect.typeOf
import community.flock.personalassistant.api.model.ApprovalRequest as ApprovalRequestDto
import community.flock.personalassistant.api.model.MessageId as MessageIdDto
import community.flock.personalassistant.api.model.ReplyStats as ReplyStatsDto
import community.flock.personalassistant.api.model.SessionId as SessionIdDto

/**
 * The ReplyStream channel over a WebSocket at /sessions/{id}/stream (docs/spec/streaming.md). Wirespec gives the message
 * type and the Sender; the socket, the path and the snapshot for a client that connects mid-reply are hand-rolled here.
 *
 * Throwaway: a push channel that reaches a closed app (Web Push, ADR 0011) replaces the socket, not the events.
 */
@Component
class ReplyStreamSocket(
    private val serialization: Wirespec.Serialization,
) : TextWebSocketHandler(),
    ReplyStreams {
    private val log = LoggerFactory.getLogger(javaClass)

    /** The clients of one Session, and the reply being written in it. Every change to one holds its lock. */
    private class Stream {
        val clients = mutableMapOf<String, Client>()
        var inFlight: ReplyEvent? = null
    }

    // One entry per Session streamed since start. A user's Sessions are few, so entries are never removed: removing one
    // would race with a client connecting to it.
    private val streams = ConcurrentHashMap<SessionId, Stream>()

    private fun stream(sessionId: SessionId) = streams.computeIfAbsent(sessionId) { Stream() }

    override fun afterConnectionEstablished(socket: WebSocketSession) {
        val sessionId = sessionIdOf(socket) ?: return socket.close(CloseStatus.BAD_DATA)
        val client = Client(socket)
        val stream = stream(sessionId)
        synchronized(stream) {
            stream.clients[socket.id] = client
            stream.inFlight?.let(client::replyStream)
        }
    }

    override fun afterConnectionClosed(socket: WebSocketSession, status: CloseStatus) {
        val stream = sessionIdOf(socket)?.let(streams::get) ?: return
        synchronized(stream) { stream.clients.remove(socket.id) }?.stop()
    }

    override fun delta(sessionId: SessionId, answers: List<MessageId>, piece: String, stats: ReplyStats) {
        val stream = stream(sessionId)
        synchronized(stream) {
            val soFar = stream.inFlight?.text.orEmpty()
            stream.inFlight = event(ReplyEventKind.SNAPSHOT, sessionId, answers, soFar + piece, stats)
            publish(stream, event(ReplyEventKind.DELTA, sessionId, answers, piece, stats))
        }
    }

    override fun done(sessionId: SessionId, reply: AssistantMessage, stats: ReplyStats) {
        val stream = stream(sessionId)
        synchronized(stream) {
            stream.inFlight = null
            publish(stream, event(ReplyEventKind.DONE, sessionId, reply.answers, reply.text, stats))
        }
    }

    override fun approvalNeeded(sessionId: SessionId, answers: List<MessageId>, approval: PendingApproval) {
        val stream = stream(sessionId)
        synchronized(stream) {
            stream.inFlight = null
            publish(stream, event(ReplyEventKind.APPROVAL_NEEDED, sessionId, answers, "", ReplyStats(0, 0, 0, 0.0), approval.toRequestDto()))
        }
    }

    override fun failed(sessionId: SessionId, answers: List<MessageId>) {
        val stream = stream(sessionId)
        synchronized(stream) {
            stream.inFlight = null
            publish(stream, event(ReplyEventKind.FAILED, sessionId, answers, "", ReplyStats(0, 0, 0, 0.0)))
        }
    }

    private fun publish(stream: Stream, event: ReplyEvent) = stream.clients.values.forEach { it.replyStream(event) }

    /**
     * One client's Sender. The reply thread only queues an event: each client sends on its own thread, in order, so a
     * stalled phone never holds back the model's output or the other clients. A client that falls [MAX_QUEUED] events
     * behind is closed; it reconnects and gets a SNAPSHOT.
     */
    private inner class Client(private val socket: WebSocketSession) : ReplyStream.Sender {
        private val sends = Executors.newSingleThreadExecutor(Thread.ofVirtual().name("reply-stream-", 0).factory())
        private val queued = AtomicInteger()

        override fun replyStream(message: ReplyEvent) {
            if (queued.incrementAndGet() > MAX_QUEUED) {
                log.debug("closing slow reply stream socket={}", socket.id)
                stop()
                runCatching { socket.close(CloseStatus.SESSION_NOT_RELIABLE) }
                return
            }
            val frame = TextMessage(serialization.serializeBody(message, typeOf<ReplyEvent>()))
            try {
                sends.execute {
                    queued.decrementAndGet()
                    send(frame)
                }
            } catch (_: RejectedExecutionException) {
                // Stopped: the socket closed.
            }
        }

        fun stop() = sends.shutdownNow()

        private fun send(frame: TextMessage) {
            try {
                if (socket.isOpen) socket.sendMessage(frame)
            } catch (e: IOException) {
                // Threat model, logging requirement 1: the type only. The client reconnects and gets a SNAPSHOT.
                log.debug("dropped a reply event for socket={}: {}", socket.id, e.javaClass.name)
            }
        }
    }

    private fun event(kind: ReplyEventKind, sessionId: SessionId, answers: List<MessageId>, text: String, stats: ReplyStats, approval: ApprovalRequestDto? = null) =
        ReplyEvent(
            kind = kind,
            sessionId = SessionIdDto(sessionId.value),
            answers = answers.map { MessageIdDto(it.value.toString()) },
            text = text,
            stats = ReplyStatsDto(stats.promptTokens.toLong(), stats.completionTokens.toLong(), stats.window.toLong(), stats.tokensPerSecond),
            approval = approval,
        )

    private fun sessionIdOf(socket: WebSocketSession): SessionId? =
        socket.uri?.path?.let(PATH::matchEntire)?.groupValues?.get(1)?.let(::SessionId)

    companion object {
        const val PATTERN = "/sessions/*/stream"
        private val PATH = Regex("/sessions/([^/]+)/stream")
        // About a minute of tokens at the speed the desktop writes.
        private const val MAX_QUEUED = 2_000
    }
}

/**
 * A browser sends a WebSocket to any origin, so the origin is checked: another site the user visits must not read the
 * conversation. The allowed origins are the dev server, `vite preview` and the tailnet name `tailscale serve` fronts.
 */
@Configuration
@EnableWebSocket
class ReplyStreamSocketConfiguration(
    private val socket: ReplyStreamSocket,
    environment: Environment,
) : WebSocketConfigurer {
    private val allowedOrigins = Binder.get(environment).bind("streaming.allowed-origins", Bindable.listOf(String::class.java)).get()

    override fun registerWebSocketHandlers(registry: WebSocketHandlerRegistry) {
        registry.addHandler(socket, ReplyStreamSocket.PATTERN).setAllowedOriginPatterns(*allowedOrigins.toTypedArray())
    }
}
