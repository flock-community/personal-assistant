package community.flock.personalassistant.adapter.outbound.wiki

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldBeEmpty
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldStartWith
import java.nio.file.Files
import java.time.Instant

class WikiFolderTest : FunSpec({
    val at = Instant.parse("2026-09-25T08:30:00Z")

    fun newRoot() = Files.createTempDirectory("wiki").resolve("vault")

    val move =
        WikiEntry(
            path = "threads/house-move.md",
            type = "Thread",
            title = "House move",
            description = "Moving to Utrecht in April.",
            body = "# House move\n\nThe move is planned for April.\n",
        )

    test("creates a missing root and writes an entry as an OKF concept document") {
        val root = newRoot()

        WikiFolder(root).write(move, at)

        Files.readString(root.resolve("threads/house-move.md")) shouldBe
            """
            ---
            type: Thread
            title: House move
            description: Moving to Utrecht in April.
            timestamp: '2026-09-25T08:30:00Z'
            ---
            # House move

            The move is planned for April.

            """.trimIndent()
    }

    test("reads an entry the user edited in Obsidian, and nothing for a missing path") {
        val root = newRoot()
        Files.createDirectories(root.resolve("people"))
        Files.writeString(
            root.resolve("people/anouk.md"),
            """
            ---
            type: Person
            title: "Anouk: my sister"
            tags: [family]
            ---
            Lives in Lisbon.
            """.trimIndent(),
        )
        val wiki = WikiFolder(root)

        wiki.read("people/anouk.md") shouldBe WikiEntry("people/anouk.md", "Person", "Anouk: my sister", null, "Lives in Lisbon.")
        wiki.read("people/nobody.md").shouldBeNull()
    }

    test("a write keeps the frontmatter keys the user added (OKF: consumers preserve unknown keys)") {
        val root = newRoot()
        val wiki = WikiFolder(root)
        wiki.write(move, at)
        val file = root.resolve("threads/house-move.md")
        Files.writeString(file, Files.readString(file).replace("---\n# House", "tags:\n- family\n---\n# House"))

        wiki.write(move.copy(description = null), at)

        Files.readString(file) shouldStartWith "---\ntype: Thread\ntitle: House move\ntimestamp: '2026-09-25T08:30:00Z'\ntags:\n- family\n---\n"
    }

    test("a file the user broke is no entry, and does not stop a write") {
        val root = newRoot()
        val wiki = WikiFolder(root)
        Files.writeString(root.resolve("broken.md"), "---\ntype: [unclosed\n---\n")
        Files.writeString(root.resolve("list.md"), "---\n- a\n---\n")
        Files.writeString(root.resolve("blank.md"), "---\ntype: ''\n---\n")

        wiki.write(move, at)

        listOf("broken.md", "list.md", "blank.md").forEach { wiki.read(it).shouldBeNull() }
        wiki.search("thread").map { it.path } shouldBe listOf("threads/house-move.md")
    }

    test("a write lists every entry in the index by type, entries the user added included") {
        val root = newRoot()
        Files.createDirectories(root.resolve("people"))
        Files.writeString(root.resolve("people/anouk.md"), "---\ntype: Person\n---\nLives in Lisbon.\n")
        val wiki = WikiFolder(root)

        wiki.write(move, at)
        wiki.write(WikiEntry("threads/new job.md", "Thread", "New job", null, "Starts in May.\n"), at)

        Files.readString(root.resolve("index.md")) shouldBe
            """
            # Person

            * [anouk](/people/anouk.md)

            # Thread

            * [House move](/threads/house-move.md) - Moving to Utrecht in April.
            * [New job](/threads/new%20job.md)

            """.trimIndent()
    }

    test("a write logs a Create or an Update under its date, the most recent first") {
        val root = newRoot()
        val wiki = WikiFolder(root)

        wiki.write(move, Instant.parse("2026-09-24T21:00:00Z"))
        wiki.write(move, at)
        wiki.write(WikiEntry("threads/new job.md", "Thread", "New job", null, "Starts in May.\n"), at)

        Files.readString(root.resolve("log.md")) shouldBe
            """
            ## 2026-09-25

            * **Create** [New job](/threads/new%20job.md)
            * **Update** [House move](/threads/house-move.md)

            ## 2026-09-24

            * **Create** [House move](/threads/house-move.md)

            """.trimIndent()
    }

    test("search matches every word of the query against the titles, descriptions and types in the index") {
        val root = newRoot()
        val wiki = WikiFolder(root)
        wiki.write(move, at)
        wiki.write(WikiEntry("threads/new job.md", "Thread", "New job", null, "Starts in Utrecht in May.\n"), at)

        wiki.search("utrecht APRIL") shouldBe listOf(WikiListing("threads/house-move.md", "Thread", "House move", "Moving to Utrecht in April."))
        wiki.search("thread job") shouldBe listOf(WikiListing("threads/new job.md", "Thread", "New job", null))
        wiki.search("may").shouldBeEmpty()
    }

    test("search finds nothing before the first write") {
        WikiFolder(newRoot()).search("move").shouldBeEmpty()
    }

    test("rejects a path outside the root, a path that is not Markdown, and the reserved index and log") {
        val wiki = WikiFolder(newRoot())

        listOf("../outside.md", "/etc/passwd.md", "notes.txt", "index.md", "Index.md", "threads/log.md").forEach { path ->
            shouldThrow<IllegalArgumentException> { wiki.write(move.copy(path = path), at) }
            shouldThrow<IllegalArgumentException> { wiki.read(path) }
        }
    }
})
