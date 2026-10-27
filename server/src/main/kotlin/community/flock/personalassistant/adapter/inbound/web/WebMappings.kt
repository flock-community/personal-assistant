package community.flock.personalassistant.adapter.inbound.web

import community.flock.personalassistant.application.port.inbound.SendMessagesCommand
import community.flock.personalassistant.application.port.inbound.SendMessagesResult
import community.flock.personalassistant.application.port.outbound.ListedSession
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.connector.StandingApproval
import community.flock.personalassistant.domain.connector.ToolKind
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.ConnectorExchangeMessage
import community.flock.personalassistant.domain.model.ClientGroupRef
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.UserMessage
import java.time.Instant
import java.util.UUID
import community.flock.personalassistant.api.model.ApprovalChoice as ApprovalChoiceDto
import community.flock.personalassistant.api.model.ApprovalDecision as ApprovalDecisionDto
import community.flock.personalassistant.api.model.ApprovalId as ApprovalIdDto
import community.flock.personalassistant.api.model.ApprovalRequest as ApprovalRequestDto
import community.flock.personalassistant.api.model.ApprovalStatus as ApprovalStatusDto
import community.flock.personalassistant.api.model.AssistantMessage as AssistantMessageDto
import community.flock.personalassistant.api.model.Disclosure as DisclosureDto
import community.flock.personalassistant.api.model.StandingApproval as StandingApprovalDto
import community.flock.personalassistant.api.model.ToolKind as ToolKindDto
import community.flock.personalassistant.api.model.Instant as InstantDto
import community.flock.personalassistant.api.model.Message as MessageDto
import community.flock.personalassistant.api.model.Role
import community.flock.personalassistant.api.model.MessageId as MessageIdDto
import community.flock.personalassistant.api.model.RecalledFact as RecalledFactDto
import community.flock.personalassistant.api.model.SendMessages as SendMessagesDto
import community.flock.personalassistant.api.model.SendMessagesReceipt as SendMessagesReceiptDto
import community.flock.personalassistant.api.model.Session as SessionDto
import community.flock.personalassistant.api.model.SessionId as SessionIdDto
import community.flock.personalassistant.api.model.SessionSummary as SessionSummaryDto
import community.flock.personalassistant.api.model.UserMessage as UserMessageDto

fun SendMessagesDto.toDomain() =
    SendMessagesCommand(
        sessionId = sessionId?.toDomain(),
        clientGroupRef = clientGroupRef?.let { ClientGroupRef(it.value) },
        messages = messages.map { it.toDomain() },
    )

fun UserMessageDto.toDomain() =
    UserMessage(
        id = messageId.toDomain(),
        authoredAt = Instant.parse(authoredAt.value),
        text = text,
        braindump = braindump == true,
    )

fun MessageIdDto.toDomain() = MessageId(UUID.fromString(value))

fun SessionIdDto.toDomain() = SessionId(value)

fun SendMessagesResult.Accepted.toDto() =
    SendMessagesReceiptDto(
        sessionId = sessionId.toDto(),
        accepted = accepted.map { it.toDto() },
    )

fun Session.toDto(threadName: String?, facts: Map<FactId, Fact>) =
    SessionDto(
        sessionId = id.toDto(),
        openedAt = openedAt.toDto(),
        closedAt = closedAt?.toDto(),
        thread = threadName,
        title = title,
        messages = messages.map { it.toDto(facts) },
    )

fun ListedSession.toDto(threadName: String?) =
    SessionSummaryDto(
        sessionId = id.toDto(),
        openedAt = openedAt.toDto(),
        closedAt = closedAt?.toDto(),
        thread = threadName,
        title = title,
    )

fun Message.toDto(facts: Map<FactId, Fact>): MessageDto =
    when (this) {
        is UserMessage -> UserMessageDto(role = Role.USER, messageId = id.toDto(), authoredAt = authoredAt.toDto(), text = text, braindump = braindump)
        is AssistantMessage ->
            AssistantMessageDto(
                role = Role.ASSISTANT,
                messageId = id.toDto(),
                authoredAt = authoredAt.toDto(),
                text = text,
                answers = answers.map { it.toDto() },
                recalled = recalled.mapNotNull(facts::get).map { RecalledFactDto(validFrom = it.validFrom.toDto(), statement = it.statement) },
            )
        // Not part of the client contract yet (PER-117): a Session does not list its Connector exchanges.
        is ConnectorExchangeMessage -> error("A Connector exchange is not a Message of a Session")
    }

fun MessageId.toDto() = MessageIdDto(value.toString())

fun SessionId.toDto() = SessionIdDto(value)

fun Instant.toDto() = InstantDto(toString())

fun PendingApproval.toRequestDto() =
    ApprovalRequestDto(
        approvalId = ApprovalIdDto(id.value.toString()),
        sessionId = sessionId.toDto(),
        connector = connector,
        tool = tool,
        kind = kind.toDto(),
        arguments = call.arguments,
        offered = ApprovalChoice.entries.filter { it in offered }.map { it.toDto() },
        requestedAt = requestedAt.toDto(),
    )

fun PendingApproval.toDecisionDto() =
    ApprovalDecisionDto(
        approvalId = ApprovalIdDto(id.value.toString()),
        status = ApprovalStatusDto.valueOf(status.name),
        choice = choice?.toDto(),
        reason = reason,
    )

fun StandingApproval.toDto() =
    StandingApprovalDto(ApprovalIdDto(id.value.toString()), connector, tool, grantedAt.toDto())

fun Disclosure.toDto() =
    DisclosureDto(
        disclosureId = id.toString(),
        sessionId = sessionId.toDto(),
        replyId = replyId.toDto(),
        connector = connector,
        tool = tool,
        arguments = arguments,
        approvalId = ApprovalIdDto(approvalId.value.toString()),
        choice = choice.toDto(),
        disclosedAt = disclosedAt.toDto(),
    )

fun ApprovalChoice.toDto() = ApprovalChoiceDto.valueOf(name)

fun ApprovalChoiceDto.toDomain() = ApprovalChoice.valueOf(name)

private fun ToolKind.toDto() = ToolKindDto.valueOf(name)
