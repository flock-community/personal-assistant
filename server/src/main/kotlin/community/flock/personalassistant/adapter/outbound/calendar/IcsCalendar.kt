package community.flock.personalassistant.adapter.outbound.calendar

import community.flock.personalassistant.application.port.outbound.Calendar
import community.flock.personalassistant.domain.calendar.CalendarEvent
import net.fortuna.ical4j.data.CalendarBuilder
import net.fortuna.ical4j.model.Component
import net.fortuna.ical4j.model.Period
import net.fortuna.ical4j.model.Property
import net.fortuna.ical4j.model.component.VEvent
import net.fortuna.ical4j.model.property.DtStart
import net.fortuna.ical4j.model.property.Location
import net.fortuna.ical4j.model.property.RecurrenceId
import net.fortuna.ical4j.model.property.Status
import net.fortuna.ical4j.model.property.Summary
import org.slf4j.LoggerFactory
import org.springframework.boot.context.properties.ConfigurationProperties
import org.springframework.boot.context.properties.EnableConfigurationProperties
import org.springframework.context.annotation.Bean
import org.springframework.context.annotation.Configuration
import org.springframework.core.env.Environment
import java.io.StringReader
import java.net.URI
import java.net.http.HttpClient
import java.net.http.HttpRequest
import java.net.http.HttpResponse
import java.time.Duration
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.ZonedDateTime
import java.time.temporal.Temporal

/** The secret ICS address of the user's calendar (ADR 0023). It is a credential: it comes from the environment only. */
@ConfigurationProperties("calendar")
class CalendarProperties(val icsUrl: String = "") {
    override fun toString() = "CalendarProperties(icsUrl=${if (icsUrl.isBlank()) "" else "<set>"})"
}

@Configuration
@EnableConfigurationProperties(CalendarProperties::class)
class CalendarConfiguration {
    @Bean
    fun calendar(properties: CalendarProperties, environment: Environment): Calendar =
        IcsCalendar(properties.icsUrl, ZoneId.of(environment.getRequiredProperty("place.zone")), httpGet())
}

/**
 * A GET that returns the body of a 200 answer. Redirects are not followed, so the request reaches only the configured
 * host (ADR 0023). The reply waits for a read, so the timeouts are short.
 */
fun httpGet(connectTimeout: Duration = Duration.ofSeconds(5), readTimeout: Duration = Duration.ofSeconds(10)): (URI) -> String {
    val client = HttpClient.newBuilder().connectTimeout(connectTimeout).followRedirects(HttpClient.Redirect.NEVER).build()
    return { uri ->
        val request = HttpRequest.newBuilder(uri).timeout(readTimeout).header("Accept", "text/calendar").GET().build()
        val response = client.send(request, HttpResponse.BodyHandlers.ofString())
        check(response.statusCode() == 200) { "status ${response.statusCode()}" }
        response.body()
    }
}

/**
 * The user's calendar from its secret ICS address (ADR 0023). A read is kept for [ttl]. A failed read keeps the events
 * of the last read that worked, and is stamped like a read that worked, so an unreachable calendar is tried once per
 * [ttl], not on every turn. An empty [url] switches the calendar off: nothing is fetched.
 *
 * The address is a credential, so no log line and no exception message names it.
 */
class IcsCalendar(
    url: String,
    private val zone: ZoneId,
    private val fetch: (URI) -> String,
    private val ttl: Duration = Duration.ofMinutes(5),
) : Calendar {
    private val log = LoggerFactory.getLogger(javaClass)
    private val address: URI? = url.trim().ifEmpty { null }?.let(::httpsAddress)
    private var events: List<VEvent>? = null
    private var readAt: Instant? = null

    override val enabled = address != null

    @Synchronized
    override fun upcoming(now: Instant, days: Int): List<CalendarEvent>? {
        val address = address ?: return null
        if (readAt?.let { Duration.between(it, now) < ttl } != true) {
            read(address)
            readAt = now
        }
        return events?.let { occurrences(it, now, now.plus(Duration.ofDays(days.toLong())), zone) }
    }

    private fun read(address: URI) {
        val started = Instant.now()
        try {
            events = parseIcs(fetch(address))
            log.debug("calendar read events={} tookMs={}", events?.size, Duration.between(started, Instant.now()).toMillis())
        } catch (e: Exception) {
            if (e is InterruptedException) Thread.currentThread().interrupt()
            log.warn("Calendar read failed after {} ms: {}; {}", Duration.between(started, Instant.now()).toMillis(), e.javaClass.name, if (events == null) "no events yet" else "keeping the last events read")
        }
    }

    private fun httpsAddress(url: String): URI {
        val uri = runCatching { URI(url) }.getOrNull()
        require(uri != null && uri.scheme.equals("https", ignoreCase = true) && !uri.host.isNullOrEmpty()) { "calendar.ics-url is not an https address" }
        return uri
    }
}

/** The VEVENTs of an ICS text. An alarm inside an event is a component of that event, not an event. */
fun parseIcs(ics: String): List<VEvent> = CalendarBuilder().build(StringReader(ics)).getComponents(Component.VEVENT)

/**
 * The occurrences of [events] that overlap [from] to [until], soonest first. A recurring event is expanded by its RRULE,
 * RDATE and EXDATE. An occurrence moved or cancelled by an event with the same UID and a RECURRENCE-ID is replaced by
 * that event. A cancelled event is left out, and so is an event whose dates do not parse. A floating time or an all-day
 * date is in [zone].
 */
fun occurrences(events: List<VEvent>, from: Instant, until: Instant, zone: ZoneId): List<CalendarEvent> {
    val overridden =
        events.mapNotNull { event ->
            val recurrenceId = event.getProperty<RecurrenceId<Temporal>>(Property.RECURRENCE_ID).orElse(null) ?: return@mapNotNull null
            runCatching { uid(event) to instant(recurrenceId.date, zone) }.getOrNull()
        }.toSet()
    return events
        .filterNot(::cancelled)
        .flatMap { event -> runCatching { occurrences(event, overridden, from, until, zone) }.getOrDefault(emptyList()) }
        .sortedWith(compareBy({ it.start }, { it.title }))
}

private fun occurrences(event: VEvent, overridden: Set<Pair<String?, Instant>>, from: Instant, until: Instant, zone: ZoneId): List<CalendarEvent> {
    val start = event.getProperty<DtStart<Temporal>>(Property.DTSTART).orElse(null)?.date ?: return emptyList()
    val master = event.getProperty<RecurrenceId<Temporal>>(Property.RECURRENCE_ID).isEmpty
    // ical4j compares the window with the event's own kind of date, and cannot compare a floating time with a zoned one.
    val window =
        when (start) {
            is LocalDate -> Period(from.atZone(zone).toLocalDate(), until.atZone(zone).toLocalDate().plusDays(1))
            is LocalDateTime -> Period(from.atZone(zone).toLocalDateTime(), until.atZone(zone).toLocalDateTime())
            else -> Period(from.atZone(zone), until.atZone(zone))
        }
    return event.calculateRecurrenceSet<Temporal>(window)
        .filterNot { master && (uid(event) to instant(it.start, zone)) in overridden }
        .filter { instant(it.start, zone) < until && instant(it.end, zone) > from }
        .map { period ->
            CalendarEvent(
                title = event.getProperty<Summary>(Property.SUMMARY).map { it.value }.orElse(""),
                start = instant(period.start, zone),
                allDay = start is LocalDate,
                location = event.getProperty<Location>(Property.LOCATION).map { it.value }.orElse(null),
            )
        }
}

private fun uid(event: VEvent): String? = event.uid.map { it.value }.orElse(null)

private fun cancelled(event: VEvent) = event.getProperty<Status>(Property.STATUS).map { it.value.equals(Status.VALUE_CANCELLED, ignoreCase = true) }.orElse(false)

private fun instant(temporal: Temporal, zone: ZoneId): Instant =
    when (temporal) {
        is Instant -> temporal
        is ZonedDateTime -> temporal.toInstant()
        is OffsetDateTime -> temporal.toInstant()
        is LocalDateTime -> temporal.atZone(zone).toInstant()
        is LocalDate -> temporal.atStartOfDay(zone).toInstant()
        else -> error("unsupported date ${temporal.javaClass.simpleName}")
    }
