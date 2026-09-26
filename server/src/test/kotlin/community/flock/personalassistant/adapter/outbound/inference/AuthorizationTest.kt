package community.flock.personalassistant.adapter.outbound.inference

import com.sun.net.httpserver.HttpServer
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import org.springframework.web.client.RestClient
import java.net.InetSocketAddress
import java.util.concurrent.CopyOnWriteArrayList

class AuthorizationTest : FunSpec() {
    init {
        afterSpec { server.stop(0) }

        test("a configured key is sent as an Authorization: Bearer header") {
            client("configured-key").get().uri("/").retrieve().toBodilessEntity()

            headers.last() shouldBe "Bearer configured-key"
        }

        test("an empty key sends no Authorization header") {
            client("").get().uri("/").retrieve().toBodilessEntity()

            headers.last() shouldBe null
        }
    }

    companion object {
        private val headers = CopyOnWriteArrayList<String?>()
        private val server =
            HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
                createContext("/") { exchange ->
                    headers.add(exchange.requestHeaders.getFirst("Authorization"))
                    exchange.sendResponseHeaders(200, -1)
                    exchange.close()
                }
                start()
            }

        private fun client(apiKey: String): RestClient = RestClient.builder().baseUrl("http://127.0.0.1:${server.address.port}").authorized(apiKey).build()
    }
}
