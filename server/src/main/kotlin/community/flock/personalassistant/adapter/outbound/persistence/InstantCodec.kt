package community.flock.personalassistant.adapter.outbound.persistence

import java.time.Instant

// Instants are stored as epoch microseconds in an INTEGER column.
internal fun encodeInstant(instant: Instant): Long =
    instant.epochSecond * 1_000_000 + instant.nano / 1_000

internal fun decodeInstant(epochMicros: Long): Instant =
    Instant.ofEpochSecond(epochMicros / 1_000_000, (epochMicros % 1_000_000) * 1_000)
