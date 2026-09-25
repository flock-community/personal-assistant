package community.flock.personalassistant.domain.recall

// The constant of the RRF paper (Cormack et al., 2009). It limits how far the first rank of one list outweighs the rest.
private const val K = 60

/**
 * Merges ranked lists into one by reciprocal rank fusion (ADR 0017): each item scores the sum of 1 / (K + rank)
 * over the lists that hold it. Equal scores keep the order of first appearance, lists taken in the order given.
 * Returns at most [limit] items, best first.
 */
fun <T> fuse(rankings: List<List<T>>, limit: Int): List<T> {
    val scores = LinkedHashMap<T, Double>()
    for (rank in 0 until (rankings.maxOfOrNull { it.size } ?: 0)) {
        for (ranking in rankings) {
            val item = ranking.getOrNull(rank) ?: continue
            scores.merge(item, 1.0 / (K + rank + 1), Double::plus)
        }
    }
    return scores.entries.sortedByDescending { it.value }.take(limit).map { it.key }
}
