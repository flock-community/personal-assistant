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
enum class ModelPart { PREFERENCE, BACKSTORY, TERM }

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
                part == other.part)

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
        return result
    }
}
