package community.flock.personalassistant.application.port.outbound

/**
 * The folder the Notebook is kept in, such as an Obsidian vault (ADR 0023). Paths are relative to it. A file is owned
 * when the folder wrote it; the folder never writes over or deletes a file it does not own.
 */
interface NotebookFolder {
    /** The file at [path], or null when there is none. */
    fun read(path: String): String?

    /**
     * Writes [content] to [path] when the file still holds [expected], or is absent when [expected] is null, so an edit
     * the user made since the last read is never written over. Returns false when it did not write.
     */
    fun write(path: String, content: String, expected: String?): Boolean

    /** Deletes the owned file at [path]. Does nothing when it is absent or not owned. */
    fun delete(path: String)

    /** The owned files, and what a write that stopped part way left behind. */
    fun owned(): List<String>
}
