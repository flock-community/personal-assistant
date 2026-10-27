package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId

/**
 * Where a reply goes while the model writes it (docs/spec/streaming.md). A view only: the stored reply is the one the
 * [SessionRepository] holds, and a client that sees none of this still gets it from there (ADR 0011).
 */
interface ReplyStreams {
    /** The model wrote [piece], the next part of the reply to [answers]. */
    fun delta(sessionId: SessionId, answers: List<MessageId>, piece: String, stats: ReplyStats)

    /** The reply is stored. */
    fun done(sessionId: SessionId, reply: AssistantMessage, stats: ReplyStats)

    /** The turn that answers [answers] ended without a reply, because [approval] waits for the user (ADR 0020): what was streamed of it is void. */
    fun approvalNeeded(sessionId: SessionId, answers: List<MessageId>, approval: PendingApproval)

    /** The reply to [answers] failed before it was stored: what was streamed of it is void. */
    fun failed(sessionId: SessionId, answers: List<MessageId>)
}

/**
 * The meters: how full the context window is, and how fast the model writes. [tokensPerSecond] counts from the first
 * token, so a cold model loading before it does not count against the speed.
 */
data class ReplyStats(val promptTokens: Int, val completionTokens: Int, val window: Int, val tokensPerSecond: Double)
