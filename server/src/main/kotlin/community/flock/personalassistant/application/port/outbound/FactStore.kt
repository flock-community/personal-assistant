package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.RelationId
import community.flock.personalassistant.domain.model.ThreadId
import java.time.Instant

interface FactStore {
    /** Stores the fact. Throws when a fact with the same id exists, or when the fact is inferred about a Relation. */
    fun save(fact: Fact)

    fun findById(id: FactId): Fact?

    /**
     * Returns at most [limit] facts that are not superseded (no end to their validity interval) and whose
     * statement contains any word of the query, best full-text match first. Returns nothing for a blank query.
     * A match scores above zero; one that scores below [minScore] is left out.
     */
    fun searchByKeyword(query: String, limit: Int, minScore: Double = 0.0): List<Fact>

    /**
     * Returns at most [limit] current facts that have an embedding, closest to [embedding] by cosine distance first.
     * The search leaves out a fact further than [maxDistance].
     */
    fun searchByEmbedding(embedding: FloatArray, limit: Int, maxDistance: Double): List<Fact>

    /** Returns at most [limit] current facts that have no embedding. */
    fun findCurrentWithoutEmbedding(limit: Int): List<Fact>

    /** Stores the embedding of the fact's statement. Does nothing when the id is unknown. */
    fun setEmbedding(id: FactId, embedding: FloatArray)

    /** Returns at most [limit] facts of the thread that are true now, newest first. */
    fun findCurrentByThread(threadId: ThreadId, limit: Int): List<Fact>

    /** Returns the preferences that are true now, newest first. */
    fun findCurrentPreferences(): List<Fact>

    /** Returns the Terms of the thread's Lexicon that are true now, newest first. */
    fun findCurrentTerms(threadId: ThreadId): List<Fact>

    /** Returns the facts extracted from the messages, in any state. */
    fun findByMessages(messageIds: Collection<MessageId>): List<Fact>

    /** Returns the facts, in any state, whose Subject is one of the Relations or that link to one. */
    fun findByRelations(ids: Collection<RelationId>): List<Fact>

    /** Returns the link Facts that are true now. */
    fun findCurrentLinks(): List<Fact>

    /** Closes the interval of a current fact at [at]. The fact stays in history. Does nothing when the fact is already closed. */
    fun supersede(id: FactId, at: Instant)

    /**
     * Replaces the statement of the fact and its full-text entry; the old text is not kept (ADR 0014).
     * Replaces the embedding, which described the old text, with [embedding] of the new one, or clears it when that is null.
     * Does nothing when the id is unknown.
     */
    fun correct(id: FactId, statement: String, embedding: FloatArray?)

    /** Destroys the fact, its full-text index entry and its embedding. Does nothing when the id is unknown. */
    fun erase(id: FactId)
}
