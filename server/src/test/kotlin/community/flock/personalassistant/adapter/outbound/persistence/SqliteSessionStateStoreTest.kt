package community.flock.personalassistant.adapter.outbound.persistence

import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import io.kotest.core.spec.style.FunSpec
import io.kotest.extensions.spring.SpringExtension
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import org.springframework.beans.factory.annotation.Autowired
import org.springframework.boot.test.context.SpringBootTest
import java.time.Instant

@SpringBootTest(properties = ["omlx.model=test-model"])
class SqliteSessionStateStoreTest : FunSpec() {
    @Autowired
    private lateinit var store: SqliteSessionStateStore

    @Autowired
    private lateinit var sessions: SqliteSessionRepository

    init {
        extensions(SpringExtension())

        test("a Session without an Extraction has no session state") {
            store.find(open()).shouldBeNull()
        }

        test("stores every field, and a later save replaces the state") {
            val id = open()
            val first = SessionState("Find a bike", "Dutch", listOf("under 800 euros", "no \"e-bikes\", ever"), listOf("A used bike."), listOf("Which size?"), listOf("before May"))
            val second = SessionState(null, null, emptyList(), emptyList(), emptyList())

            store.save(id, first)
            store.find(id) shouldBe first

            store.save(id, second)
            store.find(id) shouldBe second
        }
    }

    private fun open() = sessions.open(Session(SessionId.mint(), Instant.parse("2026-09-16T09:59:00Z"), null, emptyList()))
}
