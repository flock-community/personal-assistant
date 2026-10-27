package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.calendar.CalendarEvent
import java.time.Instant

/** The user's calendar, read by a fixed request that carries nothing from the conversation (ADR 0023). Read-only. */
interface Calendar {
    /** False when no calendar address is configured. [upcoming] then reads nothing. */
    val enabled: Boolean

    /**
     * The events that overlap the [days] days from [now], soonest first, recurrences expanded and cancelled events left
     * out. When a read fails, the events of the last read that worked. Null when off or when no read has worked yet.
     */
    fun upcoming(now: Instant, days: Int): List<CalendarEvent>?
}
