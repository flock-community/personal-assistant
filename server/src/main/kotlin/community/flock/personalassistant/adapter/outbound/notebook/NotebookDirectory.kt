package community.flock.personalassistant.adapter.outbound.notebook

import community.flock.personalassistant.application.port.outbound.FolderWrite
import community.flock.personalassistant.application.port.outbound.NotebookFolder
import community.flock.personalassistant.domain.notebook.ExportFile
import community.flock.personalassistant.domain.notebook.NotebookExport
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.FileVisitResult
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.SimpleFileVisitor
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.nio.file.attribute.BasicFileAttributes
import kotlin.io.path.deleteIfExists
import kotlin.io.path.extension
import kotlin.io.path.isDirectory
import kotlin.io.path.isRegularFile
import kotlin.io.path.listDirectoryEntries
import kotlin.io.path.name
import kotlin.io.path.readBytes
import kotlin.io.path.useLines
import kotlin.io.path.writeText

/**
 * A directory on this machine, such as an Obsidian vault, that holds the Notebook export next to the user's own notes.
 * A file is owned when its frontmatter carries [NotebookExport.OWNED_BY]. Folders whose name starts with a dot, such as
 * `.obsidian` and `.trash`, are never entered.
 */
class NotebookDirectory(root: Path) : NotebookFolder {
    private val root = root.toAbsolutePath().normalize()

    override fun replace(files: List<ExportFile>): FolderWrite {
        Files.createDirectories(root)
        val wanted = files.associateBy { target(it.path) }
        var written = 0
        var unchanged = 0
        var foreign = 0
        wanted.forEach { (path, file) ->
            val existing = if (path.isRegularFile()) String(path.readBytes()) else null
            when {
                existing == file.content -> unchanged++
                existing != null && !NotebookExport.isOwned(existing) -> foreign++
                else -> write(path, file.content).also { written++ }
            }
        }
        val stale = owned().filter { it !in wanted.keys }
        stale.forEach { path ->
            path.deleteIfExists()
            removeEmptyParents(path)
        }
        return FolderWrite(written, stale.size, unchanged, foreign)
    }

    private fun target(path: String): Path =
        root.resolve(path).normalize().also { require(it.startsWith(root) && it != root) { "a Notebook page path leaves the export folder" } }

    // The temporary file sits next to its target, so the move is a rename and Obsidian never sees half a page.
    private fun write(path: Path, content: String) {
        Files.createDirectories(path.parent)
        val temporary = path.resolveSibling(".${path.name}$TEMPORARY")
        temporary.writeText(content)
        try {
            Files.move(temporary, path, ATOMIC_MOVE, REPLACE_EXISTING)
        } catch (_: AtomicMoveNotSupportedException) {
            Files.move(temporary, path, REPLACE_EXISTING)
        }
    }

    /** The owned pages, and the temporary files a write that stopped part way left behind: they can hold an erased Fact too. */
    private fun owned(): List<Path> {
        val found = mutableListOf<Path>()
        Files.walkFileTree(
            root,
            object : SimpleFileVisitor<Path>() {
                override fun preVisitDirectory(dir: Path, attrs: BasicFileAttributes) =
                    if (dir != root && dir.name.startsWith(".")) FileVisitResult.SKIP_SUBTREE else FileVisitResult.CONTINUE

                override fun visitFile(file: Path, attrs: BasicFileAttributes): FileVisitResult {
                    if (attrs.isRegularFile && (file.name.endsWith(TEMPORARY) || isOwnedPage(file))) found.add(file)
                    return FileVisitResult.CONTINUE
                }
            },
        )
        return found
    }

    private fun isOwnedPage(file: Path) =
        file.extension == "md" && !file.name.startsWith(".") && runCatching { file.useLines(block = NotebookExport::isOwned) }.getOrDefault(false)

    private fun removeEmptyParents(path: Path) {
        var directory = path.parent
        while (directory != root && directory.startsWith(root) && directory.isDirectory() && directory.listDirectoryEntries().isEmpty()) {
            Files.delete(directory)
            directory = directory.parent
        }
    }

    private companion object {
        const val TEMPORARY = ".notebook-export.tmp"
    }
}
