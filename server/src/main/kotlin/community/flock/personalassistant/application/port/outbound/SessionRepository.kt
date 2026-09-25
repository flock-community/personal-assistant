package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId

/** A reply whose Extraction has not run (ADR 0015, Restart). For a long input, [chunksDone] chunks have been extracted. */
data class PendingExtraction(val sessionId: SessionId, val replyId: MessageId, val chunksDone: Int = 0)

interface SessionRepository {
    fun find(id: SessionId): Session?

    /** Stores the session, unless a session with the same clientGroupRef exists. Returns the id of the stored session. */
    fun open(session: Session): SessionId

    /** Appends the messages whose id is not stored yet. Returns the appended messages. */
    fun all(): List<Session>

    /** Replaces the stored session with [change] applied to it. Returns the new session, or null when the id is unknown. */
    fun update(id: SessionId, change: (Session) -> Session): Session?

    fun <M : Message> append(sessionId: SessionId, messages: List<M>): List<M>

    /** Appends the reply and records its Extraction as pending, in one write. */
    fun appendReply(sessionId: SessionId, reply: AssistantMessage)

    /** The replies whose Extraction has not run, in the order they were appended. */
    fun pendingExtractions(): List<PendingExtraction>

    /** Records that the Extraction of one more chunk of the reply's long input ran. */
    fun chunkExtracted(replyId: MessageId)

    /** Records that the Extraction of the reply ran. */
    fun extractionDone(replyId: MessageId)
}
