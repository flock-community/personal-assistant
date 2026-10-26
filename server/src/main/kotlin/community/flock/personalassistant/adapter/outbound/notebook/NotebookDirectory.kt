package community.flock.personalassistant.adapter.outbound.notebook

import community.flock.personalassistant.application.port.outbound.NotebookFolder
import community.flock.personalassistant.domain.notebook.PageFile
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
import kotlin.io.path.relativeTo
import kotlin.io.path.useLines
import kotlin.io.path.writeText

/**
 * A directory on this machine, such as an Obsidian vault, that holds the Notebook next to the user's own notes. A file
 * is owned when its frontmatter carries [PageFile.OWNED_BY]. Folders whose name starts with a dot, such as `.obsidian`
 * and `.trash`, are never entered.
 */
class NotebookDirectory(root: Path) : NotebookFolder {
    private val root = root.toAbsolutePath().normalize()

    override fun read(path: String): String? = target(path).takeIf { it.isRegularFile() }?.let { String(it.readBytes()) }

    override fun write(path: String, content: String, expected: String?): Boolean {
        val target = target(path)
        val existing = read(path)
        if (existing != expected || (existing != null && !PageFile.isOwned(existing))) return false
        if (existing == content) return true
        Files.createDirectories(target.parent)
        val temporary = target.resolveSibling(".${target.name}$TEMPORARY")
        temporary.writeText(content)
        // The temporary file sits next to its target, so the move is a rename and Obsidian never sees half a page.
        try {
            Files.move(temporary, target, ATOMIC_MOVE, REPLACE_EXISTING)
        } catch (_: AtomicMoveNotSupportedException) {
            Files.move(temporary, target, REPLACE_EXISTING)
        }
        return true
    }

    override fun delete(path: String) {
        val target = target(path)
        if (target.name.endsWith(TEMPORARY) || read(path)?.let(PageFile::isOwned) == true) {
            target.deleteIfExists()
            removeEmptyParents(target)
        }
    }

    override fun owned(): List<String> {
        if (!root.isDirectory()) return emptyList()
        val found = mutableListOf<String>()
        Files.walkFileTree(
            root,
            object : SimpleFileVisitor<Path>() {
                override fun preVisitDirectory(dir: Path, attrs: BasicFileAttributes) =
                    if (dir != root && dir.name.startsWith(".")) FileVisitResult.SKIP_SUBTREE else FileVisitResult.CONTINUE

                override fun visitFile(file: Path, attrs: BasicFileAttributes): FileVisitResult {
                    if (attrs.isRegularFile && (file.name.endsWith(TEMPORARY) || isOwnedPage(file))) found.add(file.relativeTo(root).joinToString("/"))
                    return FileVisitResult.CONTINUE
                }
            },
        )
        return found.sorted()
    }

    private fun target(path: String): Path =
        root.resolve(path).normalize().also { require(it.startsWith(root) && it != root) { "a Notebook page path leaves the folder" } }

    private fun isOwnedPage(file: Path) =
        file.extension == "md" && !file.name.startsWith(".") && runCatching { file.useLines(block = PageFile::isOwned) }.getOrDefault(false)

    private fun removeEmptyParents(path: Path) {
        var directory = path.parent
        while (directory != root && directory.startsWith(root) && directory.isDirectory() && directory.listDirectoryEntries().isEmpty()) {
            Files.delete(directory)
            directory = directory.parent
        }
    }

    private companion object {
        const val TEMPORARY = ".notebook.tmp"
    }
}
