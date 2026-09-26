package community.flock.personalassistant.domain.recall

import community.flock.personalassistant.domain.model.Message
import community.flock.personalassistant.domain.model.UserMessage

/**
 * The batch query and the window query for Recall (ADR 0015 amendment): the batch's Messages joined, then the last
 * [windowTurns] user turns of [verbatimTurns] (part 5) that are not part of the batch, joined, oldest first. Each is
 * searched by keyword and by vector, giving Recall's four ranked lists in the order [batch keyword, batch vector,
 * window keyword, window vector] (fused by [fuse]), so RRF's tie rule favours the batch.
 */
fun recallQueries(verbatimTurns: List<Message>, batch: List<UserMessage>, windowTurns: Int): List<String> {
    val batchIds = batch.map { it.id }.toSet()
    val window = verbatimTurns.filterIsInstance<UserMessage>().filter { it.id !in batchIds }.takeLast(windowTurns)
    return listOf(batch.joinToString("\n") { it.text }, window.joinToString("\n") { it.text })
}
