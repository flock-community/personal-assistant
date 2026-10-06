package community.flock.personalassistant

import com.tngtech.archunit.core.importer.ClassFileImporter
import com.tngtech.archunit.core.importer.ImportOption
import com.tngtech.archunit.lang.syntax.ArchRuleDefinition.noClasses
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.maps.shouldNotBeEmpty
import io.kotest.matchers.shouldBe
import org.springframework.boot.env.YamlPropertySourceLoader
import org.springframework.core.env.EnumerablePropertySource
import org.springframework.core.io.ClassPathResource
import java.net.InetAddress
import java.net.URI

// ADR 0002: all model traffic goes through the ModelGateway adapters, and in v0 they only talk to this machine.
// Not covered: downloads in make targets (models, sqlite-vec), libraries that open their own connections, and a base URL
// overridden by a system property or environment variable at start-up.
class EgressTest : FunSpec() {
    init {
        test("only the model adapters use an HTTP client or a socket") {
            val classes =
                ClassFileImporter()
                    .withImportOption(ImportOption.DoNotIncludeTests())
                    .importPackages("community.flock.personalassistant")

            noClasses()
                .that()
                .resideOutsideOfPackage("community.flock.personalassistant.adapter.outbound.inference..")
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
