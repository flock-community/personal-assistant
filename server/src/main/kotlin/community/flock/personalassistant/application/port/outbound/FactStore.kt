package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId

interface FactStore {
    /** Stores the fact. Throws when a fact with the same id exists, or when the fact is inferred about a Relation. */
    fun save(fact: Fact)

    fun findById(id: FactId): Fact?

    /**
     * Returns at most [limit] facts that are not superseded (no end to their validity interval) and whose
     * statement contains any word of the query, best full-text match first. Returns nothing for a blank query.
     */
    fun searchByKeyword(query: String, limit: Int): List<Fact>

    /** Returns at most [limit] facts, ordered by cosine distance of their embedding to [embedding], closest first. */
    fun searchByEmbedding(embedding: FloatArray, limit: Int): List<Fact>

    /** Destroys the fact, its full-text index entry and its embedding. Does nothing when the id is unknown. */
    fun erase(id: FactId)
}
