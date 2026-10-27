package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.ThreadId
import java.time.Instant

/** A reply whose Extraction has not run (ADR 0015, Restart). For a long input, [chunksDone] chunks have been extracted. */
data class PendingExtraction(val sessionId: SessionId, val replyId: MessageId, val chunksDone: Int = 0)

/** A Session as the session list shows it, without its Messages. */
data class ListedSession(val id: SessionId, val openedAt: Instant, val closedAt: Instant?, val threadId: ThreadId?, val title: String?)

interface SessionRepository {
    fun find(id: SessionId): Session?

    /** The Sessions with a Message from the user, newest first. */
    fun listed(): List<ListedSession>

    /** Stores the session, unless a session with the same clientGroupRef exists. Returns the id of the stored session. */
    fun open(session: Session): SessionId

    /** Appends the messages whose id is not stored yet. Returns the appended messages. */
    fun all(): List<Session>

    /** Replaces the stored session with [change] applied to it. Returns the new session, or null when the id is unknown. */
    fun update(id: SessionId, change: (Session) -> Session): Session?

    fun <M : Message> append(sessionId: SessionId, messages: List<M>): List<M>

    /** Appends the reply with the [exchanges] of its turn and records its Extraction as pending, in one write. */
    fun appendReply(sessionId: SessionId, reply: AssistantMessage, exchanges: List<ToolExchange> = emptyList())

    /** The Connector exchanges of the Session by the reply they led to, in the order they were made. */
    fun exchanges(sessionId: SessionId): Map<MessageId, List<ConnectorExchangeMessage>>

    /** Blanks what the exchanges of [replyId] that made [modelTool] with [arguments] hold of the result and the request (Erase of a Disclosure). */
    fun eraseExchangeContent(replyId: MessageId, modelTool: String, arguments: String)

    /** The replies whose Extraction has not run, in the order they were appended. */
    fun pendingExtractions(): List<PendingExtraction>

    /** Records that the Extraction of one more chunk of the reply's long input ran. */
    fun chunkExtracted(replyId: MessageId)

    /** Records that the Extraction of the reply ran. */
    fun extractionDone(replyId: MessageId)
}
