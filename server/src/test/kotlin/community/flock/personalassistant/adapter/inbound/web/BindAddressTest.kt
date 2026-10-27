package community.flock.personalassistant.adapter.inbound.web

import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import org.springframework.boot.tomcat.TomcatWebServer
import org.springframework.boot.web.server.context.WebServerApplicationContext
import java.net.InetAddress

// The backend has no authentication, so it listens on loopback only. The phone reaches it through `vite preview` behind
// `tailscale serve` (threat model: a network attacker).
@SpringBootTest(webEnvironment = SpringBootTest.WebEnvironment.RANDOM_PORT, properties = ["omlx.model=test-model"])
class BindAddressTest : FunSpec() {
    @Autowired
    private lateinit var context: WebServerApplicationContext

    init {
        extensions(SpringExtension())

        test("the backend listens on loopback only") {
            val address = (context.webServer as TomcatWebServer).tomcat.connector.getProperty("address") as InetAddress?

            address?.isLoopbackAddress shouldBe true
        }
    }
}
