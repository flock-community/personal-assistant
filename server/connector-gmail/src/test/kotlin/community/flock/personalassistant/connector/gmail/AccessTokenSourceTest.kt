package community.flock.personalassistant.connector.gmail

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldHaveSize
import io.kotest.matchers.shouldBe
import java.time.Clock
import java.time.Instant
import java.time.ZoneOffset

class AccessTokenSourceTest : FunSpec() {
    private class MutableClock(
        var now: Instant,
    ) : Clock() {
        override fun getZone() = ZoneOffset.UTC

        override fun withZone(zone: java.time.ZoneId) = this

        override fun instant(): Instant = now
    }

    init {
        test("the token is reused until a minute before it expires, then refreshed") {
            FakeGoogle().use { google ->
                google.accessTokenLifetimeSeconds = 3600
                val clock = MutableClock(Instant.parse("2026-10-06T10:00:00Z"))
                val source = AccessTokenSource(ConnectorConfig("id", "secret", "fake-refresh-token", oauthBaseUrl = google.baseUrl), HttpTransport(), clock)

                source.current() shouldBe "fake-access-token-1"
                clock.now = clock.now.plusSeconds(3539)
                source.current() shouldBe "fake-access-token-1"
                google.tokenRequests shouldHaveSize 1

                google.accessToken = "fake-access-token-2"
                clock.now = clock.now.plusSeconds(2)
                source.current() shouldBe "fake-access-token-2"
                google.tokenRequests shouldHaveSize 2
            }
        }
    }
}
