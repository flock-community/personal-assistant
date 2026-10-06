package community.flock.personalassistant.eval

import tools.jackson.databind.JsonNode
import tools.jackson.databind.json.JsonMapper

const val SEARCH_MESSAGES = "search_messages"
const val GET_MESSAGE = "get_message"

data class LookupTurn(val role: String, val text: String)

/**
 * One Message and what a correct decision about it is (PER-118, ADR 0021). [queryTerms] are the terms a correct
 * search_messages query must contain, each a case-insensitive "a|b" list of acceptable spellings; empty means any query
 * is accepted. [messageId] is the id a correct get_message call names.
 */
data class LookupCase(
    val id: String,
    val kind: String,
    val message: String,
    val needsLookup: Boolean,
    val turns: List<LookupTurn> = emptyList(),
    val tool: String? = null,
    val queryTerms: List<String> = emptyList(),
    val messageId: String? = null,
)

/** The first tool call in a model reply; [tool] is null when the model answered without calling one. */
data class ModelDecision(val tool: String?, val query: String? = null, val id: String? = null)

enum class LookupOutcome { CORRECT, MISSED, UNNEEDED, WRONG_TOOL, WRONG_ARGUMENTS }

private val mapper = JsonMapper.builder().build()

/** Reads the first tool call of an OpenAI-compatible chat completion response. Arguments may be a JSON string or an object. */
fun parseDecision(responseBody: String): ModelDecision {
    val toolCall = mapper.readTree(responseBody).path("choices").path(0).path("message").path("tool_calls").path(0)
    if (toolCall.isMissingNode || toolCall.isNull) return ModelDecision(tool = null)
    val function = toolCall.path("function")
    val raw = function.path("arguments")
    val arguments: JsonNode = if (raw.isString) runCatching { mapper.readTree(raw.asString()) }.getOrDefault(mapper.createObjectNode()) else raw
    return ModelDecision(
        tool = function.path("name").asString(null),
        query = arguments.path("query").asString(null),
        id = arguments.path("id").asString(null),
    )
}

fun score(case: LookupCase, decision: ModelDecision): LookupOutcome =
    when {
        !case.needsLookup -> if (decision.tool == null) LookupOutcome.CORRECT else LookupOutcome.UNNEEDED
        decision.tool == null -> LookupOutcome.MISSED
        decision.tool != case.tool -> LookupOutcome.WRONG_TOOL
        argumentsMatch(case, decision) -> LookupOutcome.CORRECT
        else -> LookupOutcome.WRONG_ARGUMENTS
    }

private fun argumentsMatch(case: LookupCase, decision: ModelDecision): Boolean =
    when (case.tool) {
        SEARCH_MESSAGES -> {
            val query = decision.query.orEmpty()
            case.queryTerms.all { term -> term.split("|").any { query.contains(it, ignoreCase = true) } }
        }
        GET_MESSAGE -> decision.id == case.messageId
        else -> false
    }

/** Outcome counts over all passes. Cases whose request failed are in [errors] and in no outcome. */
data class LookupTally(
    val lookupCases: Int,
    val noLookupCases: Int,
    val missed: Int,
    val unneeded: Int,
    val wrongTool: Int,
    val wrongArguments: Int,
    val errors: Int,
) {
    /** ADR 0021: at most 1 unneeded Approval prompt in 20 Messages that need no Lookup. */
    val unneededWithinBar get() = unneeded * 20 <= noLookupCases

    /** ADR 0021: at most 1 missed Lookup in 10 Messages that need one. */
    val missedWithinBar get() = missed * 10 <= lookupCases

    /** A run with errors has fewer scored cases than it claims, so it never passes. */
    val passesBar get() = errors == 0 && unneededWithinBar && missedWithinBar
}

fun tally(scored: List<Pair<LookupCase, LookupOutcome?>>): LookupTally {
    val outcomes = scored.filter { it.second != null }
    return LookupTally(
        lookupCases = outcomes.count { it.first.needsLookup },
        noLookupCases = outcomes.count { !it.first.needsLookup },
        missed = outcomes.count { it.second == LookupOutcome.MISSED },
        unneeded = outcomes.count { it.second == LookupOutcome.UNNEEDED },
        wrongTool = outcomes.count { it.second == LookupOutcome.WRONG_TOOL },
        wrongArguments = outcomes.count { it.second == LookupOutcome.WRONG_ARGUMENTS },
        errors = scored.count { it.second == null },
    )
}
