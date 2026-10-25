package community.flock.personalassistant.application.port.outbound

import community.flock.personalassistant.domain.notebook.ExportFile

/** The folder the Notebook export is written to (ADR 0023). It is written only, never read back as Facts. */
interface NotebookFolder {
    /**
     * Makes the files the folder owns exactly [files]: writes each one whose content differs, and deletes every owned
     * file that is not in [files], so an erased Fact leaves no page behind. A file the folder does not own is never
     * written or deleted; a page whose path one holds is left out and counted in the result.
     */
    fun replace(files: List<ExportFile>): FolderWrite
}

data class FolderWrite(val written: Int, val deleted: Int, val unchanged: Int, val foreign: Int)
