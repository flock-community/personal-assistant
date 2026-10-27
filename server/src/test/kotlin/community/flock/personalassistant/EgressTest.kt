package community.flock.personalassistant

import com.sun.net.httpserver.HttpServer
import com.tngtech.archunit.core.domain.JavaAccess.Predicates.target
import com.tngtech.archunit.core.domain.JavaClass.Predicates.assignableTo
import com.tngtech.archunit.core.domain.properties.HasName.Predicates.name
import com.tngtech.archunit.core.domain.properties.HasOwner.Predicates.With.owner
import com.tngtech.archunit.core.importer.ClassFileImporter
import com.tngtech.archunit.core.importer.ImportOption
import com.tngtech.archunit.lang.syntax.ArchRuleDefinition.noClasses
import community.flock.personalassistant.adapter.outbound.calendar.IcsCalendar
import community.flock.personalassistant.adapter.outbound.calendar.httpGet
import community.flock.personalassistant.application.port.outbound.Connector
import community.flock.personalassistant.application.service.OutboundPort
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
import java.nio.file.Files
import java.nio.file.Path
import java.time.ZoneId

// ADR 0002: all model traffic goes through the ModelGateway adapters, and in v0 they only talk to this machine.
// ADR 0020: every other call that leaves the machine goes through the OutboundPort to a Connector adapter. Only the
// inference adapters and the connector adapters may reach the network or start a process.
// ADR 0023: the calendar adapter is the one exception. It reaches only the host of the configured address, over HTTPS.
// Not covered: downloads in make targets (models, sqlite-vec), libraries that open their own connections, and a base URL
// overridden by a system property or environment variable at start-up.
class EgressTest : FunSpec() {
    init {
        test("only the inference, connector and calendar adapters use an HTTP client, a socket or a process") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant")

            noClasses()
                .that()
                .resideOutsideOfPackages(
                    "community.flock.personalassistant.adapter.outbound.inference..",
                    "community.flock.personalassistant.adapter.outbound.connector..",
                    "community.flock.personalassistant.adapter.outbound.calendar..",
                ).should()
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
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(ProcessBuilder::class.java.name)
                .orShould()
                .callMethod(Runtime::class.java, "exec", String::class.java)
                .orShould()
                .callMethod(Runtime::class.java, "exec", Array<String>::class.java)
                .check(classes)
        }

        test("only the OutboundPort calls a Connector, which is how every call gets its Approval and Disclosure") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant")

            onlyThePortCallsAConnector.check(classes)
        }

        test("a call to a Connector from any other class breaks that rule, also through a method reference or a class named like the port") {
            listOf(DirectCaller::class.java, ReferenceCaller::class.java, OutboundPortImpostor::class.java).forEach { violator ->
                // The class and the classes the compiler made for it, such as the one behind a method reference.
                val imported = ClassFileImporter().withImportOption { it.contains(violator.simpleName) }.importPackages("community.flock.personalassistant")
                shouldThrow<AssertionError> { onlyThePortCallsAConnector.check(imported) }
            }
        }

        test("only the connector adapters depend on one another, so the application reaches a Connector through its port") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant")

            noClasses()
                .that()
                .resideOutsideOfPackage("community.flock.personalassistant.adapter.outbound.connector..")
                .should()
                .dependOnClassesThat()
                .resideInAPackage("community.flock.personalassistant.adapter.outbound.connector..")
                .allowEmptyShould(true)
                .check(classes)
        }

        test("the connector adapters speak to their process over stdio only: no HTTP client, no socket") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant")

            noClasses()
                .that()
                .resideInAPackage("community.flock.personalassistant.adapter.outbound.connector..")
                .should()
                .dependOnClassesThat()
                .resideInAnyPackage("io.ktor.client..", "java.net.http..", "org.springframework.web.client..")
                .orShould()
                .dependOnClassesThat()
                .haveFullyQualifiedName(java.net.Socket::class.java.name)
                .allowEmptyShould(true)
                .check(classes)
        }

        test("the only place that starts a process in the backend is the one that starts the Connector process") {
            val users =
                Files.walk(Path.of("src/main/kotlin")).use { paths ->
                    paths.filter { it.toString().endsWith(".kt") && Files.readString(it).let { text -> "ProcessBuilder(" in text || "Runtime.getRuntime().exec" in text } }.map { it.fileName.toString() }.toList()
                }

            users shouldBe listOf("ConnectorProcess.kt")
        }

        test("the Gmail Connector is off in application.yml (ADR 0021)") {
            applicationYml()["connectors.gmail.enabled"] shouldBe "false"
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

    private val onlyThePortCallsAConnector =
        noClasses()
            .that()
            .resideOutsideOfPackage("community.flock.personalassistant.adapter.outbound.connector..")
            .and()
            .doNotHaveFullyQualifiedName(OutboundPort::class.java.name)
            .should()
            .accessTargetWhere(target(owner(assignableTo(Connector::class.java))).and(target(name("call"))))

    private class DirectCaller(private val connector: Connector) {
        fun call() = connector.call("search", "{}")
    }

    private class ReferenceCaller {
        fun reference(connector: Connector) = connector::call
    }

    private class OutboundPortImpostor(private val connector: Connector) {
        fun call() = connector.call("search", "{}")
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
