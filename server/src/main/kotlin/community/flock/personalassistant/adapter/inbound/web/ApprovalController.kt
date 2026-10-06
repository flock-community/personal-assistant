package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.api.endpoint.AnswerApproval
import community.flock.personalassistant.api.endpoint.EraseDisclosure
import community.flock.personalassistant.api.endpoint.ListDisclosures
import community.flock.personalassistant.api.endpoint.ListPendingApprovals
import community.flock.personalassistant.api.endpoint.ListStandingApprovals
import community.flock.personalassistant.api.endpoint.RevokeStandingApproval
import community.flock.personalassistant.api.model.Problem
import community.flock.personalassistant.application.service.AnswerResult
import community.flock.personalassistant.application.service.ApprovalService
import community.flock.personalassistant.domain.connector.ApprovalId
import org.springframework.web.bind.annotation.RestController
import java.util.UUID

@RestController
class ApprovalController(
    private val approvals: ApprovalService,
) : AnswerApproval.Handler,
    ListPendingApprovals.Handler,
    ListStandingApprovals.Handler,
    RevokeStandingApproval.Handler,
    ListDisclosures.Handler,
    EraseDisclosure.Handler {
    override suspend fun answerApproval(request: AnswerApproval.Request): AnswerApproval.Response<*> {
        val id = request.path.id.toApprovalId() ?: return AnswerApproval.Response404(Problem("approval-not-found", null))
        return when (val result = approvals.answer(id, request.body.choice.toDomain(), request.body.reason)) {
            AnswerResult.Unknown -> AnswerApproval.Response404(Problem("approval-not-found", null))
            AnswerResult.NotOffered -> AnswerApproval.Response400(Problem("approval-choice-not-offered", "The tool does not offer ${request.body.choice}"))
            is AnswerResult.Recorded -> AnswerApproval.Response200(result.approval.toDecisionDto())
            is AnswerResult.Conflict -> AnswerApproval.Response409(result.approval.toDecisionDto())
        }
    }

    override suspend fun listPendingApprovals(request: ListPendingApprovals.Request): ListPendingApprovals.Response<*> =
        ListPendingApprovals.Response200(approvals.pending().map { it.toRequestDto() })

    override suspend fun listStandingApprovals(request: ListStandingApprovals.Request): ListStandingApprovals.Response<*> =
        ListStandingApprovals.Response200(approvals.standingAlways().map { it.toDto() })

    override suspend fun revokeStandingApproval(request: RevokeStandingApproval.Request): RevokeStandingApproval.Response<*> =
        request.path.id.toApprovalId()?.let(approvals::revoke)
            ?.let { RevokeStandingApproval.Response200(it.toDto()) }
            ?: RevokeStandingApproval.Response404(Problem("approval-not-found", null))

    override suspend fun listDisclosures(request: ListDisclosures.Request): ListDisclosures.Response<*> =
        ListDisclosures.Response200(approvals.disclosures().map { it.toDto() })

    override suspend fun eraseDisclosure(request: EraseDisclosure.Request): EraseDisclosure.Response<*> =
        runCatching { UUID.fromString(request.path.id) }.getOrNull()?.let(approvals::eraseDisclosure)
            ?.let { EraseDisclosure.Response200(it.toDto()) }
            ?: EraseDisclosure.Response404(Problem("disclosure-not-found", null))

    private fun community.flock.personalassistant.api.model.ApprovalId.toApprovalId() =
        runCatching { ApprovalId(UUID.fromString(value)) }.getOrNull()
}
