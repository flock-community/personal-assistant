package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.ApprovalStore
import community.flock.personalassistant.application.port.outbound.DisclosureStore
import community.flock.personalassistant.application.port.outbound.SessionRepository
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.connector.StandingApproval
import org.slf4j.LoggerFactory
import org.springframework.stereotype.Service
import org.springframework.transaction.support.TransactionTemplate
import java.time.Clock
import java.util.UUID

sealed interface AnswerResult {
    data object Unknown : AnswerResult

    data object NotOffered : AnswerResult

    /** Recorded: this answer is the one that counts. */
    data class Recorded(val approval: PendingApproval) : AnswerResult

    /** The request was answered or withdrawn before: [approval] holds what was recorded. */
    data class Conflict(val approval: PendingApproval) : AnswerResult
}

/** What the user does with Approvals in the client (ADR 0020): answers a request, sees and revokes the ALWAYS ones, reads the Disclosures. */
@Service
class ApprovalService(
    private val approvals: ApprovalStore,
    private val disclosures: DisclosureStore,
    private val sessions: SessionRepository,
    private val replies: ReplyService,
    private val transactions: TransactionTemplate,
    private val clock: Clock,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    /** Only the first answer counts. An allowing answer continues the turn the request ended. */
    fun answer(id: ApprovalId, choice: ApprovalChoice, reason: String?): AnswerResult {
        val request = approvals.find(id) ?: return AnswerResult.Unknown
        if (choice !in request.offered) return AnswerResult.NotOffered
        val now = clock.instant()
        val first =
            checkNotNull(
                transactions.execute {
                    approvals.answer(id, choice, reason?.trim()?.takeIf { it.isNotEmpty() && choice == ApprovalChoice.DENY }, now).also { first ->
                        // A closed Session has ended its SESSION Approvals: this answer allows the one call.
                        val open = sessions.find(request.sessionId)?.isClosed == false
                        if (first && choice == ApprovalChoice.SESSION && open) approvals.grant(StandingApproval(ApprovalId.mint(), request.connector, request.tool, request.sessionId, now))
                        if (first && choice == ApprovalChoice.ALWAYS) approvals.grant(StandingApproval(ApprovalId.mint(), request.connector, request.tool, null, now))
                    }
                },
            )
        val recorded = checkNotNull(approvals.find(id))
        if (!first) return AnswerResult.Conflict(recorded)
        log.debug("answered approval={} session={} choice={}", id.value, request.sessionId.value, choice)
        replies.resume(id)
        return AnswerResult.Recorded(recorded)
    }

    fun pending(): List<PendingApproval> = approvals.pending()

    fun standingAlways(): List<StandingApproval> = approvals.standingAlways()

    /** A revoke applies to the next call. */
    fun revoke(id: ApprovalId): StandingApproval? = approvals.revokeAlways(id)

    fun disclosures(): List<Disclosure> = disclosures.all()

    /** The user erases a Disclosure. What its request still holds of what was sent goes with it, and so does the result stored with the Session. */
    fun eraseDisclosure(id: UUID): Disclosure? =
        transactions.execute {
            disclosures.delete(id)?.also {
                approvals.eraseContent(it.sessionId, it.connector, it.tool, it.arguments)
                sessions.eraseExchangeContent(it.replyId, "${it.connector}_${it.tool}", it.arguments)
            }
        }
}
