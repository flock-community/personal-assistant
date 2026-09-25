package community.flock.personalassistant.domain.model

/** A person in the user's life, created the first time the user names them plainly (ADR 0007). */
data class Relation(val id: RelationId, val name: String)
