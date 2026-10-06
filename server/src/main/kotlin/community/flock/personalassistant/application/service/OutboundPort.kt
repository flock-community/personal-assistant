package community.flock.personalassistant.application.service

import community.flock.personalassistant.application.port.outbound.ApprovalStore
import community.flock.personalassistant.application.port.outbound.Connector
import community.flock.personalassistant.application.port.outbound.DisclosureStore
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.ApprovalStatus
import community.flock.personalassistant.domain.connector.ConnectorContent
import community.flock.personalassistant.domain.connector.ConnectorTool
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.connector.ModelTool
import community.flock.personalassistant.domain.connector.PendingApproval
import community.flock.personalassistant.domain.connector.ToolCall
import community.flock.personalassistant.domain.connector.ToolExchange
import community.flock.personalassistant.domain.connector.ToolKind
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.SessionId
import org.slf4j.LoggerFactory
import org.springframework.beans.factory.ObjectProvider
import org.springframework.stereotype.Service
import tools.jackson.core.JacksonException
import tools.jackson.databind.SerializationFeature
import tools.jackson.databind.json.JsonMapper
import java.security.MessageDigest
import java.time.Clock
import java.util.HexFormat
import java.util.UUID

/**
 * The turn a call is made in: the Messages it answers, the id its reply will get, and the calls it made before.
 * [contextTainted] is true when the Context the model reads holds a Connector result.
 */
data class TurnInProgress(
    val sessionId: SessionId,
    val answers: List<MessageId>,
    val replyId: MessageId,
    val exchanges: List<ToolExchange>,
    val contextTainted: Boolean,
)

sealed interface Assessment {
    /** The model asked for something that is not on offer, or arguments that are not a JSON object. */
    data object Refused : Assessment

    /** A standing Approval covers the call. */
    data class Covered(val call: ToolCall, val arguments: String, val standing: ApprovalId, val choice: ApprovalChoice) : Assessment

    /** The user must answer before the call is made: [approval] is to be stored, and the turn ends. */
    data class NeedsApproval(val approval: PendingApproval) : Assessment
}

/**
 * The one place a call to a Connector leaves from (ADR 0020). It refuses a call without an Approval for that exact
 * request, writes the Disclosure before the call is sent, and wraps what comes back as data. Model calls go through
 * the ModelGateway, which ADR 0002 made their one port. Without a Connector the model is offered no tools.
 * Threat model, logging requirement 1: connector and tool names, ids and counts only. Never arguments or content.
 */
@Service
class OutboundPort(
    connectors: ObjectProvider<Connector>,
    private val approvals: ApprovalStore,
    private val disclosures: DisclosureStore,
    private val clock: Clock,
) {
    private val log = LoggerFactory.getLogger(javaClass)

    private data class Offered(val connector: Connector, val tool: ConnectorTool) {
        val modelName get() = "${connector.name}_${tool.name}"
    }

    private val offered: Map<String, Offered>

    init {
        val all = connectors.orderedStream().toList()
        all.forEach { require(NAME.matches(it.name)) { "A Connector name is lowercase letters, digits and dashes: '${it.name}'" } }
        require(all.map { it.name }.distinct().size == all.size) { "Two Connectors have the same name" }
        val tools = all.flatMap { c -> c.tools.map { Offered(c, it) } }
        require(tools.map { it.modelName }.distinct().size == tools.size) { "Two Connector tools have the same name for the model" }
        offered = tools.associateBy { it.modelName }
    }

    fun tools(): List<ModelTool> = offered.values.map { ModelTool(it.modelName, it.tool.description, it.tool.parametersSchema) }

    /** Decides what the model's [call] needs, in the [turn]. Nothing is sent. */
    fun assess(turn: TurnInProgress, call: ToolCall): Assessment {
        val target = offered[call.name] ?: return Assessment.Refused
        val arguments = canonicalJson(call.arguments) ?: return Assessment.Refused
        val canonicalCall = call.copy(arguments = arguments)
        // ADR 0020 amendment: while the model reads Connector content, in its Context or from a call of this turn, an Outward Act is asked again, even under an ALWAYS.
        val askAgain = target.tool.kind == ToolKind.OUTWARD_ACT && (turn.contextTainted || turn.exchanges.any { it.connectorContent })
        val standing = approvals.standing(target.connector.name, target.tool.name, turn.sessionId)?.takeUnless { askAgain }
        if (standing != null) {
            val choice = if (standing.sessionId == null) ApprovalChoice.ALWAYS else ApprovalChoice.SESSION
            return Assessment.Covered(canonicalCall, arguments, standing.id, choice)
        }
        return Assessment.NeedsApproval(
            PendingApproval(
                id = ApprovalId.mint(),
                sessionId = turn.sessionId,
                connector = target.connector.name,
                tool = target.tool.name,
                kind = target.tool.kind,
                offered = target.tool.offered,
                call = canonicalCall,
                argumentsHash = hash(arguments),
                answers = turn.answers,
                replyId = turn.replyId,
                exchanges = turn.exchanges,
                requestedAt = clock.instant(),
            ),
        )
    }

    /** Sends a call a standing Approval covers. */
    fun send(turn: TurnInProgress, covered: Assessment.Covered): ToolExchange {
        val target = checkNotNull(offered[covered.call.name])
        return send(turn.sessionId, turn.replyId, target, covered.call, covered.arguments, covered.standing, covered.choice)
    }

    /**
     * What the model is told about a request the user answered. A refusal gives the reason. An allowance sends the call,
     * unless it was sent before a restart, or the stored arguments no longer match their hash: then nothing is sent.
     */
    fun resolve(pending: PendingApproval): ToolExchange {
        val call = pending.call
        if (pending.status == ApprovalStatus.DENIED) return ToolExchange(call, declined(pending.reason))
        pending.result?.let { return ToolExchange(call, it, connectorContent = true) }
        val target = offered[call.name]?.takeIf { it.connector.name == pending.connector && it.tool.name == pending.tool }
        val choice = pending.choice
        val refusal =
            when {
                target == null || choice == null || choice == ApprovalChoice.DENY -> "That call is no longer on offer, so nothing was sent."
                hash(call.arguments) != pending.argumentsHash -> "The request changed after the user approved it, so nothing was sent."
                disclosures.existsFor(pending.id) -> "The call may have been sent before the backend restarted. It was not sent again."
                else -> null
            }
        if (refusal != null) {
            log.warn("refused approved call approval={} connector={} tool={}", pending.id.value, pending.connector, pending.tool)
            return ToolExchange(call, refusal)
        }
        return send(pending.sessionId, pending.replyId, checkNotNull(target), call, call.arguments, pending.id, checkNotNull(choice))
            .also { approvals.recordResult(pending.id, it.result) }
    }

    private fun send(
        sessionId: SessionId,
        replyId: MessageId,
        target: Offered,
        call: ToolCall,
        arguments: String,
        approval: ApprovalId,
        choice: ApprovalChoice,
    ): ToolExchange {
        disclosures.save(
            Disclosure(UUID.randomUUID(), sessionId, replyId, target.connector.name, target.tool.name, arguments, approval, choice, clock.instant()),
        )
        log.debug("sending session={} connector={} tool={} approval={}", sessionId.value, target.connector.name, target.tool.name, approval.value)
        return try {
            ToolExchange(call, ConnectorContent.wrap(target.connector.name, target.tool.name, target.connector.call(target.tool.name, arguments)), connectorContent = true)
        } catch (e: RuntimeException) {
            log.warn("connector call failed session={} connector={} tool={}: {}", sessionId.value, target.connector.name, target.tool.name, e.javaClass.name)
            // An Outward Act that failed or timed out may still have been made. The note says so and the exchange counts as
            // Connector content, so a retry under a standing Approval asks the user again.
            if (target.tool.kind == ToolKind.OUTWARD_ACT) ToolExchange(call, MAY_HAVE_BEEN_MADE, connectorContent = true)
            else ToolExchange(call, "The call failed, so there is no result.")
        }
    }

    private fun declined(reason: String?) = "The user declined this request." + reason?.let { " Their reason: $it" }.orEmpty()

    companion object {
        private val NAME = Regex("[a-z0-9-]+")

        const val MAY_HAVE_BEEN_MADE = "The call may have been made; check before asking again."

        const val WITHDRAWN_NOTE = "The user went on without approving this request, so it was not made."

        private val canonicalMapper = JsonMapper.builder().enable(SerializationFeature.ORDER_MAP_ENTRIES_BY_KEYS).build()

        /** The JSON object with its keys in order, at every level, so the same arguments always have the same hash. Null when [arguments] is not an object. */
        fun canonicalJson(arguments: String): String? =
            try {
                (canonicalMapper.readValue(arguments.ifBlank { "{}" }, Any::class.java) as? Map<*, *>)?.let(canonicalMapper::writeValueAsString)
            } catch (_: JacksonException) {
                null
            }

        fun hash(canonicalArguments: String): String =
            HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(canonicalArguments.toByteArray(Charsets.UTF_8)))
    }
}
