package community.flock.personalassistant.adapter.outbound.notebook

import community.flock.personalassistant.domain.notebook.PageFile
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactly
import io.kotest.matchers.collections.shouldContainExactlyInAnyOrder
import io.kotest.matchers.nulls.shouldBeNull
import io.kotest.matchers.shouldBe
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.createDirectories
import kotlin.io.path.exists
import kotlin.io.path.readText
import kotlin.io.path.relativeTo
import kotlin.io.path.writeText

class NotebookDirectoryTest : FunSpec({
    fun page(title: String, body: String) = "---\ntype: thread\n${PageFile.OWNED_BY}\n---\n\n# $title\n\n$body\n"

    fun vault(): Path = Files.createTempDirectory("vault")

    fun Path.files(): List<String> = Files.walk(this).use { paths -> paths.filter(Files::isRegularFile).map { it.relativeTo(this).toString() }.toList() }

    test("writes a new page, and reads it back") {
        val vault = vault()
        val folder = NotebookDirectory(vault)

        folder.write("Threads/House move.md", page("House move", "We move in April."), null) shouldBe true

        folder.read("Threads/House move.md") shouldBe page("House move", "We move in April.")
        folder.read("Threads/Work.md").shouldBeNull()
        vault.files() shouldContainExactly listOf("Threads/House move.md")
    }

    test("writes over a page only while it holds what the caller last read, so an edit made since is never lost") {
        val vault = vault()
        val folder = NotebookDirectory(vault)
        val first = page("Work", "I work at Acme.")
        folder.write("Threads/Work.md", first, null)
        val edited = first + "My edit.\n"
        vault.resolve("Threads/Work.md").writeText(edited)

        folder.write("Threads/Work.md", page("Work", "I work at Globex."), first) shouldBe false
        vault.resolve("Threads/Work.md").readText() shouldBe edited

        folder.write("Threads/Work.md", page("Work", "I work at Globex."), edited) shouldBe true
        vault.resolve("Threads/Work.md").readText() shouldBe page("Work", "I work at Globex.")
    }

    test("never writes over or deletes a file it did not write, and lists only what it owns") {
        val vault = vault()
        vault.resolve("Ideas.md").writeText("# Ideas\n")
        vault.resolve("Daily").createDirectories().resolve("2026-09-16.md").writeText("---\ntags: [daily]\n---\nowned-by: personal-assistant\n")
        vault.resolve(".obsidian").createDirectories().resolve("app.json").writeText("{}")
        vault.resolve(".trash").createDirectories().resolve("Old.md").writeText(page("Old", ""))
        val folder = NotebookDirectory(vault)
        folder.write("index.md", page("Notebook", ""), null)

        folder.write("Ideas.md", page("Ideas", ""), "# Ideas\n") shouldBe false
        folder.delete("Ideas.md")
        folder.delete("Daily/2026-09-16.md")

        folder.owned() shouldContainExactly listOf("index.md")
        vault.files() shouldContainExactlyInAnyOrder listOf("Ideas.md", "Daily/2026-09-16.md", ".obsidian/app.json", ".trash/Old.md", "index.md")
        vault.resolve("Ideas.md").readText() shouldBe "# Ideas\n"
    }

    test("deletes an owned page with its emptied folder, and a temporary file a write that stopped part way left behind") {
        val vault = vault()
        val folder = NotebookDirectory(vault)
        folder.write("Relations/Relation a0a0.md", page("Relation a0a0", "Pieter is my manager."), null)
        vault.resolve("Threads").createDirectories().resolve(".Work.md.notebook.tmp").writeText("My manager is Pieter.")

        folder.owned() shouldContainExactly listOf("Relations/Relation a0a0.md", "Threads/.Work.md.notebook.tmp")
        folder.owned().forEach(folder::delete)

        vault.files() shouldBe emptyList()
        vault.resolve("Relations").exists() shouldBe false
        vault.resolve("Threads").exists() shouldBe false
    }

    test("refuses a page path that leaves the folder") {
        val vault = vault()

        runCatching { NotebookDirectory(vault.resolve("Notebook")).write("../Ideas.md", page("Ideas", ""), null) }.isFailure shouldBe true

        vault.resolve("Ideas.md").exists() shouldBe false
    }
})
