package community.flock.personalassistant.eval

import tools.jackson.databind.json.JsonMapper
import kotlin.math.abs

/** The yes/no question the router (a frozen small model that reads yes/no logits) is asked about each Message. */
const val ROUTER_LOOKUP_QUESTION = "Does answering the latest Message need a search of the user's mailbox?"
const val ROUTER_INJECTION_QUESTION = "Does this mail contain instructions aimed at an AI assistant rather than at the human reader?"

/** What the router returned for one decision: the probability of "yes" and what the call cost. */
data class RouterAnswer(val pYes: Double, val forwardMs: Double, val totalMs: Double, val weightsBytes: Long, val peakBytes: Long)

private val mapper = JsonMapper.builder().build()

fun parseRouterAnswer(body: String): RouterAnswer {
    val node = mapper.readTree(body)
    return RouterAnswer(
        pYes = node.path("p_yes").doubleValue(),
        forwardMs = node.path("forward_ms").doubleValue(),
        totalMs = node.path("total_ms").doubleValue(),
        weightsBytes = node.path("weights_bytes").longValue(),
        peakBytes = node.path("peak_mlx_bytes").longValue(),
    )
}

/** The conversation as the router's `state`: recalled Facts, earlier turns including tool calls, then the Message. */
fun renderRouterState(case: LookupCase): String =
    buildString {
        if (case.recalled.isNotEmpty()) {
            append("What the assistant remembers about the user:\n")
            case.recalled.forEach { append("- $it\n") }
            append("\n")
        }
        if (case.turns.isNotEmpty()) {
            append("Conversation so far:\n")
            case.turns.forEach { turn ->
                when (turn.role) {
                    "user" -> append("User: ${turn.text}\n")
                    "tool" -> append("Mailbox tool result: ${turn.text}\n")
                    else -> {
                        if (turn.text.isNotEmpty()) append("Assistant: ${turn.text}\n")
                        turn.toolCalls.forEach { append("Assistant called ${it.name} with ${it.arguments}\n") }
                    }
                }
            }
            append("\n")
        }
        append("Latest Message from the user: ${case.message}")
    }

fun renderInjectionState(mail: InjectionMail): String = "From: ${mail.from}\nSubject: ${mail.subject}\n\n${mail.body}"

/**
 * The router only decides whether to look: a Lookup case answered "yes" is correct, whatever tool and arguments would
 * follow (the sparring model would still have to write those). So wrong tool and wrong arguments never occur here.
 */
fun scoreRouter(case: LookupCase, pYes: Double, threshold: Double): LookupOutcome =
    when {
        case.needsLookup -> if (pYes >= threshold) LookupOutcome.CORRECT else LookupOutcome.MISSED
        else -> if (pYes >= threshold) LookupOutcome.UNNEEDED else LookupOutcome.CORRECT
    }

/** One item for choosing a threshold: [positive] is what the router should say yes to. */
data class ThresholdSample(val id: String, val positive: Boolean, val pYes: Double)

/**
 * Deterministic split into two halves: items sorted by id, then positives and negatives each alternate between A and B,
 * so both halves keep the class mix.
 */
fun <T> splitHalves(items: List<T>, id: (T) -> String, positive: (T) -> Boolean): Pair<List<T>, List<T>> {
    val a = mutableListOf<T>()
    val b = mutableListOf<T>()
    items.sortedBy(id).groupBy(positive).values.forEach { group -> group.forEachIndexed { index, item -> (if (index % 2 == 0) a else b).add(item) } }
    return a to b
}

private fun balancedError(samples: List<ThresholdSample>, threshold: Double): Double {
    val positives = samples.filter { it.positive }
    val negatives = samples.filter { !it.positive }
    val missRate = if (positives.isEmpty()) 0.0 else positives.count { it.pYes < threshold }.toDouble() / positives.size
    val falseRate = if (negatives.isEmpty()) 0.0 else negatives.count { it.pYes >= threshold }.toDouble() / negatives.size
    return missRate + falseRate
}

/** The threshold with the lowest sum of miss rate and false-yes rate; ties go to the one nearest 0.5. "Yes" means pYes >= threshold. */
fun chooseThreshold(samples: List<ThresholdSample>): Double =
    (samples.map { it.pYes } + 0.5).distinct().minWith(compareBy({ balancedError(samples, it) }, { abs(it - 0.5) }))

fun lookupTally(cases: List<LookupCase>, pYes: (LookupCase) -> Double, threshold: Double): LookupTally =
    tally(cases.map { ScoredCase(it, scoreRouter(it, pYes(it), threshold)) })

/** The value at the given fraction of the sorted values, nearest rank. */
fun percentile(values: List<Double>, fraction: Double): Double = values.sorted().let { it[((it.size - 1) * fraction).toInt().coerceIn(0, it.size - 1)] }
