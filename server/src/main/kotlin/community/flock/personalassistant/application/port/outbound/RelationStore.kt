package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.model.Relation
import community.flock.personalassistant.domain.model.RelationId

interface RelationStore {
    fun all(): List<Relation>

    fun find(id: RelationId): Relation?

    /** Returns the Relation with this name, ignoring case, and creates it when there is none. Two spellings are two Relations. */
    fun named(name: String): Relation

    /** Destroys the Relation. Throws while a link Fact links to it. Facts about it must be erased first: nothing else checks them. */
    fun erase(id: RelationId)
}
