package community.flock.personalassistant.domain

import community.flock.personalassistant.domain.model.Fact
import community.flock.personalassistant.domain.model.FactId
import community.flock.personalassistant.domain.model.MessageId
import community.flock.personalassistant.domain.model.ModelPart
import community.flock.personalassistant.domain.model.Provenance
import community.flock.personalassistant.domain.model.RelationId
import community.flock.personalassistant.domain.model.Session
import community.flock.personalassistant.domain.model.SessionId
import community.flock.personalassistant.domain.model.Subject
import community.flock.personalassistant.domain.model.Thread
import community.flock.personalassistant.domain.model.ThreadId
import community.flock.personalassistant.domain.model.UserMessage
import community.flock.personalassistant.domain.notebook.ExportFile
import community.flock.personalassistant.domain.notebook.Notebook
import community.flock.personalassistant.domain.notebook.NotebookExport
import community.flock.personalassistant.domain.notebook.NotebookPage
import community.flock.personalassistant.domain.notebook.PageType
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldNotContain
import java.time.Instant
import java.util.UUID

class NotebookTest : FunSpec({
    fun at(day: Int, minute: Int = 0) = Instant.parse("2026-09-%02dT08:%02d:00Z".format(day, minute))

    fun uuid(prefix: String) = UUID.fromString("$prefix-0000-4000-8000-000000000000")

    val move = Thread(ThreadId(uuid("7a7a0000")), "House move")
    val anouk = Subject.Relation(RelationId(uuid("a0a00000")))
    val march = UserMessage(MessageId(uuid("11111111")), at(16), "we move in march, the spot is the new house")
    val april = UserMessage(MessageId(uuid("33333333")), at(23), "it's april now, Anouk helps, and I dread it")
    val marchFact = Fact(FactId.mint(), "The move is planned for March.", Subject.User, Provenance.ASSERTED, at(16), at(23), move.id, march.id, null)
    val spotTerm = Fact(FactId.mint(), "The spot is the new house.", Subject.User, Provenance.ASSERTED, at(16), null, move.id, march.id, null, ModelPart.TERM)
    val aprilFact = Fact(FactId.mint(), "The move is planned for April.", Subject.User, Provenance.CONFIRMED, at(23), null, move.id, april.id, null)
    val anoukFact = Fact(FactId.mint(), "Anouk helps with the move.", anouk, Provenance.ASSERTED, at(23), null, move.id, april.id, null)
    val dreadFact = Fact(FactId.mint(), "The user dreads the move.", Subject.User, Provenance.INFERRED, at(23), null, move.id, april.id, null)
    val first = Session(SessionId("aaaa"), at(16), null, listOf(march), move.id, closedAt = at(16, 30))
    val second = Session(SessionId("bbbb"), at(23), null, listOf(april), move.id)

    fun render(facts: List<Fact> = listOf(marchFact, spotTerm, aprilFact, anoukFact, dreadFact)) =
        Notebook.pages(listOf(second, first), facts, mapOf(move.id to move))

    fun List<NotebookPage>.page(title: String) = single { it.title == title }

    test("renders the index, a page and a Lexicon page per Thread, a page per Relation and a Session log page per day") {
        render().map { it.path } shouldContainExactly
            listOf(
                "Notebook.md",
                "Threads/House move.md",
                "Lexicon/Lexicon of House move.md",
                "Relations/Relation a0a00000.md",
                "Session log/Session log 2026-09-23.md",
                "Session log/Session log 2026-09-16.md",
            )
    }

    test("the index links every page by its path") {
        render().page("Notebook").markdown shouldBe
            """
            # Notebook

            ## Threads

            - [[Threads/House move|House move]] · [[Lexicon/Lexicon of House move|Lexicon of House move]]

            ## Relations

            - [[Relations/Relation a0a00000|Relation a0a00000]]

            ## Session log

            - [[Session log/Session log 2026-09-23|Session log 2026-09-23]]
            - [[Session log/Session log 2026-09-16|Session log 2026-09-16]]

            """.trimIndent()
    }

    test("a Thread page lists its current and superseded Facts without its Terms or Inferences, and the days it came up") {
        val page = render().page("House move")
        page.markdown shouldBe
            """
            # House move

            Lexicon: [[Lexicon/Lexicon of House move|Lexicon of House move]]

            ## Current

            - 2026-09-23: The move is planned for April.
            - 2026-09-23: Anouk helps with the move. · [[Relations/Relation a0a00000|Relation a0a00000]]

            ## Superseded

            - 2026-09-16: The move is planned for March. (superseded 2026-09-23)

            ## Sessions

            - [[Session log/Session log 2026-09-23|Session log 2026-09-23]]
            - [[Session log/Session log 2026-09-16|Session log 2026-09-16]]

            """.trimIndent()
        page.type shouldBe PageType.THREAD
        page.ids shouldContainExactly listOf(move.id.value.toString())
        page.updated shouldBe at(23)
    }

    test("a Lexicon page lists the Terms of its Thread") {
        render().page("Lexicon of House move").markdown shouldBe
            """
            # Lexicon of House move

            Thread: [[Threads/House move|House move]]

            ## Current

            - 2026-09-16: The spot is the new house.

            ## Superseded

            None.

            """.trimIndent()
    }

    test("a Relation page lists the Facts about that person with their Thread") {
        render().page("Relation a0a00000").markdown shouldBe
            """
            # Relation a0a00000

            ## Current

            - 2026-09-23: Anouk helps with the move. · [[Threads/House move|House move]]

            ## Superseded

            None.

            """.trimIndent()
    }

    test("a Session log page holds the Sessions of its day, in the Session log's own template") {
        val page = render().page("Session log 2026-09-16")
        page.markdown shouldBe
            """
            # Session log 2026-09-16

            ## 2026-09-16 · [[Threads/House move|House move]]

            Opened 2026-09-16 08:00, closed 2026-09-16 08:30.

            - 2026-09-16: The move is planned for March. (superseded 2026-09-23)
            - 2026-09-16: The spot is the new house.

            """.trimIndent()
        page.ids shouldContainExactly listOf("aaaa")
        page.day shouldBe "2026-09-16"
        page.updated shouldBe at(23)
    }

    test("no page shows an Inference") {
        render().forEach { it.markdown shouldNotContain dreadFact.statement }
    }

    test("an erased Fact is on no page, and a Relation with no Facts left has no page") {
        val pages = render(listOf(marchFact, spotTerm, aprilFact))

        pages.map { it.path } shouldContainExactly
            listOf(
                "Notebook.md",
                "Threads/House move.md",
                "Lexicon/Lexicon of House move.md",
                "Session log/Session log 2026-09-23.md",
                "Session log/Session log 2026-09-16.md",
            )
        pages.forEach { it.markdown shouldNotContain anoukFact.statement }
    }

    test("a Thread name loses the characters that would end a link or leave the folder, and names that then clash keep their id") {
        val slash = Thread(ThreadId(uuid("bbbb0000")), "Work/Acme [Q3]")
        val colon = Thread(ThreadId(uuid("cccc0000")), "Work:Acme [Q3]")
        val hidden = Thread(ThreadId(uuid("dddd0000")), "..secret")

        Notebook.pages(emptyList(), emptyList(), listOf(slash, colon, hidden).associateBy { it.id })
            .filter { it.type == PageType.THREAD }
            .map { it.path } shouldContainExactly
            listOf("Threads/secret.md", "Threads/Work Acme Q3 bbbb0000.md", "Threads/Work Acme Q3 cccc0000.md")
    }

    test("the export puts frontmatter with the type, ids, update time and owner marker before each page") {
        val files = NotebookExport.files(render())

        files.single { it.path == "Threads/House move.md" }.content.lines().take(10).joinToString("\n") shouldBe
            """
            ---
            type: thread
            id: 7a7a0000-0000-4000-8000-000000000000
            updated: 2026-09-23T08:00
            owned-by: personal-assistant
            ---

            > [!info] Rendered from the Notebook
            > The personal assistant writes this page again whenever the Notebook changes. An edit here is overwritten and never read back. To change what it holds, say so in a Session.

            """.trimIndent()
        files.single { it.path == "Session log/Session log 2026-09-23.md" }.content.lines().take(7) shouldContainExactly
            listOf("---", "type: session-log", "date: 2026-09-23", "sessions:", "  - bbbb", "updated: 2026-09-23T08:00", "owned-by: personal-assistant")
        files.forEach { NotebookExport.isOwned(it.content) shouldBe true }
    }

    test("a file is owned only when its frontmatter carries the marker") {
        NotebookExport.isOwned("---\ntype: thread\nowned-by: personal-assistant\n---\n# House move\n") shouldBe true
        NotebookExport.isOwned("---\ntags: [work]\n---\nowned-by: personal-assistant\n") shouldBe false
        NotebookExport.isOwned("# My own note\nowned-by: personal-assistant\n") shouldBe false
        NotebookExport.isOwned("") shouldBe false
    }

    test("the export renders the same files from the same Facts") {
        NotebookExport.files(render()) shouldBe NotebookExport.files(render())
        NotebookExport.files(render()).map(ExportFile::path) shouldContainExactly render().map { it.path }
    }
})
