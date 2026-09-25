package community.flock.personalassistant.adapter.outbound.persistence

import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldNotContain
import io.kotest.matchers.shouldBe
import org.flywaydb.core.Flyway
import java.nio.file.Files
import java.sql.DriverManager

/** ADR 0016: V3 upgrades a V2 database in place and keeps its rows. */
class SessionStateMigrationTest : FunSpec({
    test("V3 moves each Session's intent into session_states and counts no chunks of a pending Extraction yet") {
        val url = "jdbc:sqlite:${Files.createTempDirectory("migration").resolve("personal-assistant.sqlite")}"
        fun flyway(target: String) = Flyway.configure().dataSource(url, "", "").locations("classpath:db/migration").target(target).load()

        flyway("2").migrate()
        DriverManager.getConnection(url).use { connection ->
            connection.createStatement().use {
                it.executeUpdate("INSERT INTO sessions (id, opened_at, intent) VALUES ('with-intent', 0, 'Plan the move'), ('without-intent', 0, NULL)")
                it.executeUpdate("INSERT INTO messages (id, session_id, role, authored_at, text, answers, recalled) VALUES ('reply', 'with-intent', 'ASSISTANT', 0, 'Go on.', '', '')")
                it.executeUpdate("INSERT INTO pending_extractions (reply_id) VALUES ('reply')")
            }
        }

        flyway("latest").migrate()

        DriverManager.getConnection(url).use { connection ->
            connection.createStatement().use { statement ->
                statement.executeQuery("SELECT session_id, intent, language, constraints, removed_constraints, decisions, open_questions FROM session_states").use { rows ->
                    val states = generateSequence { if (rows.next()) (1..7).map { rows.getString(it) } else null }.toList()
                    states shouldContainExactly listOf(listOf("with-intent", "Plan the move", null, "[]", "[]", "[]", "[]"))
                }
                statement.executeQuery("SELECT reply_id, chunks_done FROM pending_extractions").use { rows ->
                    rows.next() shouldBe true
                    rows.getString(1) to rows.getInt(2) shouldBe ("reply" to 0)
                }
                statement.executeQuery("SELECT name FROM pragma_table_info('sessions')").use { rows ->
                    generateSequence { if (rows.next()) rows.getString(1) else null }.toList() shouldNotContain "intent"
                }
            }
        }
    }
})
