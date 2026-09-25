package community.flock.personalassistant.domain.model

import java.time.Instant
import java.util.UUID

@JvmInline
value class FactId(val value: UUID) {
    companion object {
        fun mint() = FactId(UUID.randomUUID())
    }
}

@JvmInline
value class RelationId(val value: UUID) {
    companion object {
        fun mint() = RelationId(UUID.randomUUID())
    }
}

sealed interface Subject {
    data object User : Subject
    data class Relation(val id: RelationId) : Subject
}

enum class Provenance { ASSERTED, INFERRED, CONFIRMED }

/** The durable part of the model of the user that a Fact belongs to, for the parts Context Assembly selects by part. */
enum class ModelPart { PREFERENCE, TERM }

data class Fact(
    val id: FactId,
    val statement: String,
    val subject: Subject,
    val provenance: Provenance,
    val validFrom: Instant,
    val validTo: Instant?,
    val threadId: ThreadId?,
    val messageId: MessageId,
    // Null until the embedding model has embedded the statement (ADR 0017).
    val embedding: FloatArray?,
    val part: ModelPart? = null,
    /** Set on a link Fact only: the user said that the Relation of [subject] and this one are one person (ADR 0007). */
    val linkedTo: RelationId? = null,
) {

    override fun equals(other: Any?): Boolean =
        this === other ||
            (other is Fact &&
                id == other.id &&
                statement == other.statement &&
                subject == other.subject &&
                provenance == other.provenance &&
                validFrom == other.validFrom &&
                validTo == other.validTo &&
                threadId == other.threadId &&
                messageId == other.messageId &&
                embedding.contentEquals(other.embedding) &&
                part == other.part &&
                linkedTo == other.linkedTo)

    override fun hashCode(): Int {
        var result = id.hashCode()
        result = 31 * result + statement.hashCode()
        result = 31 * result + subject.hashCode()
        result = 31 * result + provenance.hashCode()
        result = 31 * result + validFrom.hashCode()
        result = 31 * result + (validTo?.hashCode() ?: 0)
        result = 31 * result + (threadId?.hashCode() ?: 0)
        result = 31 * result + messageId.hashCode()
        result = 31 * result + embedding.contentHashCode()
        result = 31 * result + (part?.hashCode() ?: 0)
        result = 31 * result + (linkedTo?.hashCode() ?: 0)
        return result
    }
}

/** The Relations the Fact is about: its Subject, and the Relation it links to. */
val Fact.relations: List<RelationId> get() = listOfNotNull((subject as? Subject.Relation)?.id, linkedTo)

/** [start] and every Relation that the current link Facts among [links] join to it, directly or through other Relations. */
fun linkedRelations(start: Set<RelationId>, links: List<Fact>): Set<RelationId> {
    val pairs = links.filter { it.validTo == null && it.linkedTo != null }.map { it.relations }
    return generateSequence(start) { found -> (found + pairs.filter { pair -> pair.any { it in found } }.flatten()).takeIf { it.size > found.size } }.last()
}
