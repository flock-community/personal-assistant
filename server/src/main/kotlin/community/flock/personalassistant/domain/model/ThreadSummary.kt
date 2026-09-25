package community.flock.personalassistant.domain.model

/** The text Consolidation wrote about one Thread, and the Facts it was written from, so Erase finds it (ADR 0001). */
data class ThreadSummary(
    val threadId: ThreadId,
    val text: String,
    val madeFrom: List<FactId>,
)
