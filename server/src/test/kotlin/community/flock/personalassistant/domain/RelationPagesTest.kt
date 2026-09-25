package community.flock.personalassistant.domain

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.Relation
import community.flock.personalassistant.domain.model.RelationId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.notebook.RelationPages
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import java.time.Instant

class RelationPagesTest : FunSpec({
    fun at(day: Int) = Instant.parse("2026-09-%02dT08:00:00Z".format(day))

    fun fact(about: Relation, statement: String, day: Int, validTo: Instant? = null, linkedTo: Relation? = null) =
        Fact(FactId.mint(), statement, Subject.Relation(about.id), Provenance.ASSERTED, at(day), validTo, null, MessageId.mint(), null, linkedTo = linkedTo?.id)

    test("renders one page for each group of Relations the user linked, with their Facts, and marks superseded ones") {
        val (al, alice, bob, carl) = listOf("Al", "Alice", "Bob", "Carl").map { Relation(RelationId.mint(), it) }

        val page =
            RelationPages.render(
                listOf(bob, alice, al, carl),
                listOf(
                    fact(al, "Al plays chess.", 16),
                    fact(alice, "My sister Alice moves to Utrecht.", 17),
                    fact(al, "Al is Alice.", 18, linkedTo = alice),
                    fact(bob, "Bob is Carl.", 18, validTo = at(19), linkedTo = carl),
                    fact(carl, "Carl lives in Delft.", 19),
                ),
            )

        page shouldBe
            """
            # Relations

            ## Al · Alice

            - 2026-09-16: Al plays chess.
            - 2026-09-17: My sister Alice moves to Utrecht.
            - 2026-09-18: Al is Alice.

            ## Bob

            - 2026-09-18: Bob is Carl. (superseded 2026-09-19)

            ## Carl

            - 2026-09-18: Bob is Carl. (superseded 2026-09-19)
            - 2026-09-19: Carl lives in Delft.

            """.trimIndent()
    }

    test("renders nothing when there are no Relations") {
        RelationPages.render(emptyList(), emptyList()) shouldBe ""
    }
})
