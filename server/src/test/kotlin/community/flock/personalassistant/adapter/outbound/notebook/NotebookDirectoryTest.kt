package community.flock.personalassistant.adapter.outbound.notebook

import community.flock.personalassistant.application.port.outbound.FolderWrite
import community.flock.personalassistant.domain.notebook.ExportFile
import community.flock.personalassistant.domain.notebook.NotebookExport
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.collections.shouldContainExactlyInAnyOrder
import io.kotest.matchers.shouldBe
import io.kotest.matchers.string.shouldNotContain
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.FileTime
import java.time.Instant
import kotlin.io.path.createDirectories
import kotlin.io.path.exists
import kotlin.io.path.getLastModifiedTime
import kotlin.io.path.readText
import kotlin.io.path.relativeTo
import kotlin.io.path.setLastModifiedTime
import kotlin.io.path.writeText

class NotebookDirectoryTest : FunSpec({
    fun page(path: String, body: String) = ExportFile(path, "---\ntype: thread\n${NotebookExport.OWNED_BY}\n---\n\n# $path\n\n$body\n")

    fun vault(): Path = Files.createTempDirectory("vault")

    fun Path.files(): List<String> = Files.walk(this).use { paths -> paths.filter(Files::isRegularFile).map { it.relativeTo(this).toString() }.toList() }

    test("writes each page under the folder") {
        val vault = vault()

        NotebookDirectory(vault).replace(listOf(page("Notebook.md", "Index"), page("Threads/House move.md", "We move in April."))) shouldBe FolderWrite(2, 0, 0, 0)

        vault.files() shouldContainExactlyInAnyOrder listOf("Notebook.md", "Threads/House move.md")
        vault.resolve("Threads/House move.md").readText() shouldBe page("Threads/House move.md", "We move in April.").content
    }

    test("a page holding an erased Fact is written again without it, and a page with nothing left is deleted with its empty folder") {
        val vault = vault()
        val folder = NotebookDirectory(vault)
        folder.replace(
            listOf(
                page("Notebook.md", "[[Relations/Relation a0a0|Relation a0a0]]"),
                page("Threads/Work.md", "My manager is Pieter.\nI work at Acme."),
                page("Relations/Relation a0a0.md", "Pieter is my manager."),
            ),
        )

        folder.replace(listOf(page("Notebook.md", "No Relations."), page("Threads/Work.md", "I work at Acme."))) shouldBe FolderWrite(2, 1, 0, 0)

        vault.files() shouldContainExactlyInAnyOrder listOf("Notebook.md", "Threads/Work.md")
        vault.resolve("Threads/Work.md").readText() shouldNotContain "Pieter"
        vault.resolve("Relations").exists() shouldBe false
    }

    test("leaves the user's own notes, Obsidian's settings and a hidden folder alone, and never writes over a file it did not write") {
        val vault = vault()
        vault.resolve("Ideas.md").writeText("# Ideas\n\nPieter is my manager.\n")
        vault.resolve("Daily").createDirectories().resolve("2026-09-16.md").writeText("---\ntags: [daily]\n---\nowned-by: personal-assistant\n")
        vault.resolve(".obsidian").createDirectories().resolve("app.json").writeText("{}")
        vault.resolve(".trash").createDirectories().resolve("Old.md").writeText(page("Old.md", "").content)
        vault.resolve("Threads").createDirectories().resolve("Work.md").writeText("# My own Work note\n")

        NotebookDirectory(vault).replace(listOf(page("Notebook.md", "Index"), page("Threads/Work.md", "I work at Acme."))) shouldBe FolderWrite(1, 0, 0, 1)
        NotebookDirectory(vault).replace(emptyList()) shouldBe FolderWrite(0, 1, 0, 0)

        vault.files() shouldContainExactlyInAnyOrder listOf("Ideas.md", "Daily/2026-09-16.md", ".obsidian/app.json", ".trash/Old.md", "Threads/Work.md")
        vault.resolve("Threads/Work.md").readText() shouldBe "# My own Work note\n"
    }

    test("an edit to an owned page is overwritten, and an unchanged page is not written again") {
        val vault = vault()
        val folder = NotebookDirectory(vault)
        val work = page("Threads/Work.md", "I work at Acme.")
        val index = page("Notebook.md", "Index")
        folder.replace(listOf(index, work))
        vault.resolve("Threads/Work.md").writeText(work.content + "My edit.\n")
        val untouched = FileTime.from(Instant.parse("2026-01-01T00:00:00Z"))
        vault.resolve("Notebook.md").setLastModifiedTime(untouched)

        folder.replace(listOf(index, work)) shouldBe FolderWrite(1, 0, 1, 0)

        vault.resolve("Threads/Work.md").readText() shouldBe work.content
        vault.resolve("Notebook.md").getLastModifiedTime() shouldBe untouched
    }

    test("deletes a temporary file a write that stopped part way left behind") {
        val vault = vault()
        vault.resolve("Threads").createDirectories().resolve(".Work.md.notebook-export.tmp").writeText("My manager is Pieter.")

        NotebookDirectory(vault).replace(listOf(page("Notebook.md", "Index"))) shouldBe FolderWrite(1, 1, 0, 0)

        vault.files() shouldContainExactlyInAnyOrder listOf("Notebook.md")
    }

    test("refuses a page path that leaves the folder") {
        val vault = vault()

        runCatching { NotebookDirectory(vault.resolve("Notebook")).replace(listOf(page("../Ideas.md", ""))) }.isFailure shouldBe true

        vault.resolve("Ideas.md").exists() shouldBe false
    }
})
