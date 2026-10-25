package community.flock.personalassistant.adapter.outbound.calendar

import com.sun.net.httpserver.HttpServer
import community.flock.personalassistant.domain.calendar.CalendarEvent
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldNotContain
import java.io.IOException
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.URI
import java.time.Duration
import java.time.Instant
import java.time.ZoneId

class IcsCalendarTest : FunSpec({
    val zone = ZoneId.of("Europe/Amsterdam")
    val address = "https://calendar.example.com/calendar/ical/secret-token/basic.ics"
    val fixture = checkNotNull(IcsCalendarTest::class.java.classLoader.getResource("calendar/fixture.ics")).readText()
    val now = Instant.parse("2026-10-26T06:00:00Z")

    fun event(title: String, start: String, location: String? = null, allDay: Boolean = false) = CalendarEvent(title, Instant.parse(start), allDay, location)

    test("the events of the window, soonest first: recurrences expanded, an EXDATE and a moved occurrence applied, cancelled and alarm text left out") {
        occurrences(parseIcs(fixture), now, now.plus(Duration.ofDays(10)), zone) shouldContainExactly
            listOf(
                event("Early call", "2026-10-26T05:30:00Z"),
                event("Standup", "2026-10-26T08:30:00Z", "Zoom"),
                event("Day off", "2026-10-26T23:00:00Z", allDay = true),
                event("Lunch with Anouk about the move to Lisbon and what it means for the kids", "2026-10-28T11:30:00Z", "Café Lauw, Utrecht"),
                event("Dentist", "2026-10-29T12:00:00Z"),
                event("Yoga", "2026-10-30T07:00:00Z"),
                event("Standup (moved)", "2026-11-02T10:00:00Z", "Zoom"),
                event("Standup", "2026-11-04T08:30:00Z", "Zoom"),
            )
    }

    test("an ICS text with LF line ends parses the same") {
        occurrences(parseIcs(fixture.replace("\r\n", "\n")), now, now.plus(Duration.ofDays(1)), zone).map { it.title } shouldContainExactly
            listOf("Early call", "Standup", "Day off")
    }

    test("a calendar with an empty address is off and fetches nothing") {
        val calendar = IcsCalendar("", zone, { error("no fetch when off") })

        calendar.enabled shouldBe false
        calendar.upcoming(now, 7).shouldBeNull()
    }

    test("an address that is not https stops the backend, and the message does not name it") {
        val failure = shouldThrow<IllegalArgumentException> { IcsCalendar("http://calendar.example.com/secret-token/basic.ics", zone, { "" }) }

        failure.message!! shouldNotContain "secret-token"
    }

    test("a read is kept for five minutes") {
        var fetches = 0
        val calendar = IcsCalendar(address, zone, { fetches++; fixture })

        calendar.upcoming(now, 1)
        calendar.upcoming(now.plus(Duration.ofMinutes(4)), 1)
        fetches shouldBe 1
        calendar.upcoming(now.plus(Duration.ofMinutes(5)), 1)
        fetches shouldBe 2
    }

    test("a failed read keeps the last events, and is not tried again until five minutes have passed") {
        var fetches = 0
        var reachable = true
        val calendar = IcsCalendar(address, zone, { fetches++; if (reachable) fixture else throw IOException("unreachable") })
        val first = calendar.upcoming(now, 7)

        reachable = false
        val later = now.plus(Duration.ofMinutes(6))
        calendar.upcoming(later, 7) shouldBe occurrences(parseIcs(fixture), later, later.plus(Duration.ofDays(7)), zone)
        calendar.upcoming(later.plus(Duration.ofMinutes(1)), 7)
        fetches shouldBe 2
        first?.size shouldBe 6
    }

    test("before any read works, the calendar has no events to give") {
        val calendar = IcsCalendar(address, zone, { throw IOException("unreachable") })

        calendar.enabled shouldBe true
        calendar.upcoming(now, 7).shouldBeNull()
    }

    test("text that is not ICS counts as a failed read") {
        IcsCalendar(address, zone, { "<html>not a calendar</html>" }).upcoming(now, 7).shouldBeNull()
    }

    test("the GET returns the body of a 200 answer") {
        val server = HttpServer.create(InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0)
        server.createContext("/") { exchange ->
            val body = fixture.toByteArray()
            exchange.sendResponseHeaders(200, body.size.toLong())
            exchange.responseBody.use { it.write(body) }
        }
        server.start()
        try {
            httpGet()(URI("http://127.0.0.1:${server.address.port}/basic.ics")) shouldBe fixture
        } finally {
            server.stop(0)
        }
    }
})
