package community.flock.personalassistant

import com.sun.net.httpserver.HttpServer
import com.tngtech.archunit.core.importer.ClassFileImporter
import com.tngtech.archunit.core.importer.ImportOption
import com.tngtech.archunit.lang.syntax.ArchRuleDefinition.noClasses
import community.flock.personalassistant.adapter.outbound.calendar.IcsCalendar
import community.flock.personalassistant.adapter.outbound.calendar.httpGet
import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.maps.shouldNotBeEmpty
import io.kotest.matchers.shouldBe
import org.springframework.boot.env.YamlPropertySourceLoader
import org.springframework.core.env.EnumerablePropertySource
import org.springframework.core.io.ClassPathResource
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.URI
import java.time.ZoneId

// ADR 0002: all model traffic goes through the ModelGateway adapters, and in v0 they only talk to this machine.
// ADR 0023: the calendar adapter is the one exception. It reaches only the host of the configured address, over HTTPS.
// Not covered: downloads in make targets (models, sqlite-vec), libraries that open their own connections, and a base URL
// overridden by a system property or environment variable at start-up.
class EgressTest : FunSpec() {
    init {
        test("only the model adapters and the calendar adapter use an HTTP client or a socket") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant")

            noClasses()
                .that()
                .resideOutsideOfPackages(
                    "community.flock.personalassistant.adapter.outbound.inference..",
                    "community.flock.personalassistant.adapter.outbound.calendar..",
                )
                .should()
                .dependOnClassesThat()
                .resideInAnyPackage(
                    "org.springframework.web.client..",
                    "org.springframework.web.reactive.function.client..",
                    "org.springframework.http.client..",
                    "org.springframework.web.socket.client..",
                    "java.net.http..",
                    "java.nio.channels..",
                ).orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.Socket::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.DatagramSocket::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.URL::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.URLConnection::class.java.name)
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.HttpURLConnection::class.java.name)
                // A URL made from a URI reaches the network (URL.readText) without a dependency on URL that ArchUnit sees.
                .orShould()
                .callMethod(URI::class.java, "toURL")
                .check(classes)
        }

        test("every model base URL in application.yml points at this machine") {
            val baseUrls = applicationYml().filterKeys { it.endsWith("base-url") }

            baseUrls.shouldNotBeEmpty()
            baseUrls.filterValues { !isLoopback(it) } shouldBe emptyMap()
        }

        test("the calendar address in application.yml comes from the environment, so no address is committed") {
            applicationYml()["calendar.ics-url"] shouldBe "\${CALENDAR_ICS_URL:}"
        }

        test("the calendar adapter refuses an address that is not https, and does not follow a redirect off its host") {
            shouldThrow<IllegalArgumentException> { IcsCalendar("http://calendar.example.com/basic.ics", ZoneId.of("UTC"), { "" }) }

            val server = HttpServer.create(InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0)
            server.createContext("/") { exchange ->
                exchange.responseHeaders.add("Location", "https://elsewhere.example.com/")
                exchange.sendResponseHeaders(302, -1)
                exchange.close()
            }
            server.start()
            try {
                shouldThrow<IllegalStateException> { httpGet()(URI("http://127.0.0.1:${server.address.port}/basic.ics")) }
            } finally {
                server.stop(0)
            }
        }
    }

    private fun applicationYml(): Map<String, String> =
        YamlPropertySourceLoader()
            .load("application", ClassPathResource("application.yml"))
            .filterIsInstance<EnumerablePropertySource<*>>()
            .flatMap { source -> source.propertyNames.map { it to source.getProperty(it).toString() } }
            .toMap()

    // URI leaves the host null for names it cannot parse (gpu_box) or a missing scheme, and getByName(null) is loopback.
    private fun isLoopback(url: String): Boolean =
        runCatching { URI(url).host?.let { InetAddress.getByName(it).isLoopbackAddress } ?: false }.getOrDefault(false)
}
