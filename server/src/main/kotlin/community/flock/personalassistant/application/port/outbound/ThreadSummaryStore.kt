package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary

interface ThreadSummaryStore {
    fun find(threadId: ThreadId): ThreadSummary?

    /** Replaces the summary of the Thread. Throws when a Fact it was made from does not exist. */
    fun save(summary: ThreadSummary)

    /** Destroys the summary of the Thread. Does nothing when it has none. */
    fun erase(threadId: ThreadId)

    /** The Threads whose summary was made from the Fact. */
    fun threadsMadeFrom(factId: FactId): List<ThreadId>

    /** Destroys every summary made from the Fact and returns their Threads (ADR 0001). */
    fun eraseMadeFrom(factId: FactId): List<ThreadId>

    /** Records that the summaries of the Threads are due to be written again. */
    fun markPending(threadIds: Collection<ThreadId>)

    /** The Threads whose summary is due to be written again. */
    fun pending(): List<ThreadId>

    /** Records that the summary of the Thread was written again, or that it has no Facts left to be written from. */
    fun consolidated(threadId: ThreadId)
}
