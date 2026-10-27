package community.flock.personalassistant.domain

import community.flock.personalassistant.domain.audit.AuditExport
import community.flock.personalassistant.domain.audit.AuditPage
import community.flock.personalassistant.domain.connector.ApprovalChoice
import community.flock.personalassistant.domain.connector.ApprovalId
import community.flock.personalassistant.domain.connector.Disclosure
import community.flock.personalassistant.domain.context.SessionState
import community.flock.personalassistant.domain.model.AssistantMessage
import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.RelationId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.ThreadSummary
import community.flock.personalassistant.domain.model.UserMessage
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldNotContain
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldContain
import io.kotest.matchers.string.shouldNotContain
import io.kotest.matchers.string.shouldStartWith
import java.time.Instant
import java.util.UUID

class AuditExportTest : FunSpec({
    fun at(day: Int, minute: Int = 0) = Instant.parse("2026-09-%02dT08:%02d:00Z".format(day, minute))

    fun uuid(prefix: String) = UUID.fromString("$prefix-0000-4000-8000-000000000000")

    val move = Thread(ThreadId(uuid("7a7a0000")), "House move")
    val march = UserMessage(MessageId(uuid("11111111")), at(16), "we move in march")
    val marchFact = Fact(FactId.mint(), "The move is planned for March.", Subject.User, Provenance.ASSERTED, at(16), at(23), move.id, march.id, null)
    val closeReply = AssistantMessage(MessageId(uuid("22222222")), at(16, 1), "March is close.", listOf(march.id))
    val april = UserMessage(MessageId(uuid("33333333")), at(23), "it's april now, and I dread it")
    val aprilFact = Fact(FactId.mint(), "The move is planned for April.", Subject.User, Provenance.ASSERTED, at(23), null, move.id, april.id, null)
    val dreadFact = Fact(FactId.mint(), "The user dreads the move.", Subject.User, Provenance.INFERRED, at(23), null, move.id, april.id, null)
    val aprilReply = AssistantMessage(MessageId(uuid("44444444")), at(23, 1), "April then.", listOf(april.id), recalled = listOf(marchFact.id))
    val first =
        Session(
            SessionId(uuid("aaaa0000").toString()), at(16), null, listOf(march, closeReply), move.id,
            closedAt = at(16, 30),
        )
    val second = Session(SessionId(uuid("bbbb0000").toString()), at(23), null, listOf(april, aprilReply), move.id)

    val summary = ThreadSummary(move.id, "The move is planned for April.\nThe user dreads it.", listOf(dreadFact.id, aprilFact.id))

    fun render() =
        AuditExport.render(
            listOf(second, first),
            listOf(marchFact, aprilFact, dreadFact),
            mapOf(move.id to move),
            mapOf(move.id to summary),
            mapOf(first.id to SessionState.EMPTY.copy(intent = "Plan the move.")),
        )

    fun List<AuditPage>.page(title: String) = single { it.title == title }

    test("renders the index, one page per Session, Thread and Subject, and places them in a vault") {
        render().map { it.path } shouldContainExactly
            listOf(
                "Index.md",
                "Sessions/Session 2026-09-16 aaaa.md",
                "Sessions/Session 2026-09-23 bbbb.md",
                "Threads/Thread House move 7a7a.md",
                "Subjects/The user.md",
            )
    }

    test("the index links every page with its counts") {
        render().page("Index").markdown shouldBe
            """
            # Index

            ## Sessions (2)

            - [[Session 2026-09-16 aaaa]] · House move · Messages: 2 · Statements: 1
            - [[Session 2026-09-23 bbbb]] · House move · Messages: 2 · Statements: 2

            ## Threads (1)

            - [[Thread House move 7a7a]] · current Facts: 2 · superseded: 1

            ## Subjects (1)

            - [[The user]] · Facts: 3

            """.trimIndent()
    }

    test("a Session page lists every Message, the Statements under each user Message and the Facts each reply recalled") {
        render().page("Session 2026-09-16 aaaa").markdown shouldBe
            """
            # Session 2026-09-16 aaaa

            Opened 2026-09-16 08:00, closed 2026-09-16 08:30.

            Thread: [[Thread House move 7a7a]]

            Intent: Plan the move.

            ## User · 11111111

            2026-09-16 08:00

            > we move in march

            Statements:

            - 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]

            ## Assistant · 22222222

            2026-09-16 08:01

            > March is close.

            Recalled nothing.

            """.trimIndent()

        render().page("Session 2026-09-23 bbbb").markdown shouldBe
            """
            # Session 2026-09-23 bbbb

            Opened 2026-09-23 08:00.

            Thread: [[Thread House move 7a7a]]

            ## User · 33333333

            2026-09-23 08:00

            > it's april now, and I dread it

            Statements:

            - 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
            - 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

            ## Assistant · 44444444

            2026-09-23 08:01

            > April then.

            Recalled:

            - 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]

            """.trimIndent()
    }

    test("a Thread page shows its Thread summary and the Facts it was made from, then current Facts, superseded Facts and the Sessions that used it") {
        render().page("Thread House move 7a7a").markdown shouldBe
            """
            # Thread House move 7a7a

            ## Thread summary

            > The move is planned for April.
            > The user dreads it.

            Made from:

            - 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
            - 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

            ## Current Facts

            - 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
            - 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

            ## Superseded Facts

            - 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]

            ## Sessions

            - [[Session 2026-09-16 aaaa]]
            - [[Session 2026-09-23 bbbb]]

            """.trimIndent()
    }

    test("a Thread page without a Thread summary says so") {
        AuditExport.render(listOf(second, first), listOf(marchFact, aprilFact, dreadFact), mapOf(move.id to move), emptyMap())
            .page("Thread House move 7a7a").markdown shouldStartWith "# Thread House move 7a7a\n\n## Thread summary\n\nNone.\n\n## Current Facts"
    }

    test("the user's page lists every Fact about the user by Thread, inferred and superseded ones included") {
        render().page("The user").markdown shouldBe
            """
            # The user

            ## House move

            - 2026-09-16 08:00 – 2026-09-23 08:00 · asserted · The move is planned for March. · [[Session 2026-09-16 aaaa#User · 11111111]] · [[Thread House move 7a7a]]
            - 2026-09-23 08:00 – current · asserted · The move is planned for April. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]
            - 2026-09-23 08:00 – current · **inferred** · The user dreads the move. · [[Session 2026-09-23 bbbb#User · 33333333]] · [[Thread House move 7a7a]]

            """.trimIndent()
    }

    test("every link names a page, and every heading it names is on that page") {
        val pages = render()
        val link = Regex("""\[\[([^\]#|]+)(?:#([^\]|]+))?]]""")
        val broken =
            pages.flatMap { page -> link.findAll(page.markdown).map { it.groupValues[1] to it.groupValues[2] } }
                .filterNot { (title, heading) ->
                    val target = pages.singleOrNull { it.title == title }
                    target != null && (heading.isEmpty() || target.markdown.lines().any { it.trimStart('#', ' ') == heading && it.startsWith("#") })
                }
        broken.shouldBeEmpty()
    }

    test("a Fact about a Relation gets its own Subject page, and a Fact without a Thread says so") {
        val relation = RelationId(uuid("5e5e0000"))
        val sister = Fact(FactId.mint(), "My sister lives in Utrecht.", Subject.Relation(relation), Provenance.ASSERTED, at(16), null, null, march.id, null)

        val pages = AuditExport.render(listOf(first), listOf(sister), emptyMap(), emptyMap())

        pages.page("Relation 5e5e").markdown shouldBe
            """
            # Relation 5e5e

            ## No thread

            - 2026-09-16 08:00 – current · asserted · My sister lives in Utrecht. · [[Session 2026-09-16 aaaa#User · 11111111]] · No thread

            """.trimIndent()
    }

    test("every Disclosure renders under the reply it was made for and on a Disclosures page, and a Session without one has none") {
        val disclosure =
            Disclosure(
                uuid("d15c0000"), first.id, closeReply.id, "mail", "search", """{"query":"visa"}""", ApprovalId(uuid("a0a00000")), ApprovalChoice.ONCE, at(16, 1),
            )

        val pages = AuditExport.render(listOf(first, second), listOf(marchFact, aprilFact), mapOf(move.id to move), emptyMap(), disclosures = listOf(disclosure))

        pages.page("Session 2026-09-16 aaaa").markdown shouldContain
            "Sent out:\n\n- 2026-09-16 08:01 · mail search · {\"query\":\"visa\"} · once · [[Session 2026-09-16 aaaa#Assistant · 22222222]]\n"
        pages.page("Session 2026-09-23 bbbb").markdown shouldNotContain "Sent out"
        pages.page("Disclosures").markdown shouldContain """{"query":"visa"}"""
        pages.page("Index").markdown shouldContain "## Disclosures (1)\n\n- [[Disclosures]]"
        render().map { it.title } shouldNotContain "Disclosures"
    }
})
