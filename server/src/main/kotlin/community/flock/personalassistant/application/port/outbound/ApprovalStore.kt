package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.connector.StandingApproval
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.model.SessionId
import java.time.Instant
import java.util.UUID

interface ApprovalStore {
    fun save(approval: PendingApproval)

    fun find(id: ApprovalId): PendingApproval?

    /** The requests nobody answered or withdrew, oldest first. */
    fun pending(): List<PendingApproval>

    /** Records the answer if the request is still pending. Returns false when it was answered or withdrawn already: the first answer counts. */
    fun answer(id: ApprovalId, choice: ApprovalChoice, reason: String?, at: Instant): Boolean

    /** Withdraws the pending requests of the Session and returns them. */
    fun withdrawPending(sessionId: SessionId): List<PendingApproval>

    /** The requests the user answered whose turn did not continue yet, oldest first. */
    fun answeredNotResumed(): List<PendingApproval>

    /** The requests of the Session a new Message withdrew, which the model was not told about yet. */
    fun withdrawnNotTold(sessionId: SessionId): List<PendingApproval>

    /** Keeps what the Connector returned, so a restart does not call it again. */
    fun recordResult(id: ApprovalId, result: String)

    /** Keeps every call the turn after the answer made so far. A restart continues from them. */
    fun recordProgress(id: ApprovalId, exchanges: List<ToolExchange>)

    /**
     * After a Disclosure of the call to [connector] [tool] with [arguments] was erased in the Session: blanks that call
     * wherever an approval row of the Session holds it, as its own call and result or among the calls its turn made.
     */
    fun eraseContent(sessionId: SessionId, connector: String, tool: String, arguments: String)

    /** The Session closed: its SESSION Approvals end. */
    fun endSessionApprovals(sessionId: SessionId)

    /** The turn that followed the answer is over: what it held of the Connector's content is dropped. */
    fun markResumed(id: ApprovalId)

    fun markTold(ids: List<ApprovalId>)

    /** Stores the standing Approval unless one with the same scope exists. Returns the one that holds. */
    fun grant(approval: StandingApproval): StandingApproval

    /** The ALWAYS Approval of the tool, or the SESSION Approval of the tool in the Session. */
    fun standing(connector: String, tool: String, sessionId: SessionId): StandingApproval?

    fun standingAlways(): List<StandingApproval>

    /** Removes the ALWAYS Approval. Returns it, or null when there is none with that id. */
    fun revokeAlways(id: ApprovalId): StandingApproval?
}

interface DisclosureStore {
    fun save(disclosure: Disclosure)

    /** Newest first. */
    fun all(): List<Disclosure>

    /** Erases the Disclosure. Returns it, or null when there is none with that id. */
    fun delete(id: UUID): Disclosure?

    fun existsFor(approvalId: ApprovalId): Boolean
}
