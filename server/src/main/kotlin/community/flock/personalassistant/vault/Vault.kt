package community.flock.personalassistant.vault

import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.FileTime
import java.nio.file.attribute.PosixFilePermissions

/**
 * The database as the backend uses it: a plain SQLite file in [workDir], which must be memory-backed (a tmpfs), and
 * the sealed copy of it in [sealedFile], the only copy on disk. Unlocking decrypts the one into the other; sealing writes it back.
 */
class Vault(private val sealedFile: Path, workDir: Path) {
    val workingDb: Path = workDir.resolve("personal-assistant.sqlite")
    private var key: VaultKey? = null
    private var sealedState: Pair<FileTime, Long>? = null

    val needsSetup: Boolean get() = !SealedFile.exists(sealedFile)

    /** First start: the passphrase becomes the key to an empty database. */
    @Synchronized
    fun setup(passphrase: CharArray) {
        check(needsSetup) { "the vault exists already" }
        Files.createDirectories(sealedFile.parent)
        key = SealedFile.newKey(passphrase)
        Files.write(workingDb, ByteArray(0))
        restrict(workingDb)
        seal(force = true)
    }

    @Synchronized
    fun unlock(passphrase: CharArray) {
        key = SealedFile.open(sealedFile, passphrase, workingDb)
        restrict(workingDb)
        sealedState = stateOf(workingDb)
    }

    /** Writes the working database back to the sealed file when it changed since the last seal. The caller keeps SQLite from writing meanwhile. */
    @Synchronized
    fun seal(force: Boolean = false) {
        val key = checkNotNull(key) { "the vault is locked" }
        if (!force && stateOf(workingDb) == sealedState) return
        val state = stateOf(workingDb)
        SealedFile.seal(workingDb, sealedFile, key)
        restrict(sealedFile)
        sealedState = state
    }

    private fun stateOf(file: Path) = Files.getLastModifiedTime(file) to Files.size(file)

    // Best effort: a filesystem without POSIX permissions (Windows) has nothing to restrict.
    private fun restrict(file: Path) {
        runCatching { Files.setPosixFilePermissions(file, PosixFilePermissions.fromString("rw-------")) }
    }

    companion object {
        /** The vault the environment asks for, or null: development and the tests run on a plain database file. */
        fun fromEnvironment(env: Map<String, String> = System.getenv()): Vault? {
            val sealed = env["PERSONAL_ASSISTANT_VAULT_FILE"] ?: return null
            val work = env["PERSONAL_ASSISTANT_VAULT_WORK_DIR"] ?: error("PERSONAL_ASSISTANT_VAULT_WORK_DIR is not set")
            return Vault(Path.of(sealed), Path.of(work))
        }

        @Volatile
        var active: Vault? = null
    }
}
