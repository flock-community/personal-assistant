package community.flock.personalassistant.vault

import org.bouncycastle.crypto.generators.Argon2BytesGenerator
import org.bouncycastle.crypto.params.Argon2Parameters
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.EOFException
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.nio.ByteBuffer
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardCopyOption
import java.nio.file.StandardOpenOption
import java.security.SecureRandom
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

class WrongPassphrase : Exception("wrong passphrase, or the vault file was changed")

/** The key a passphrase derives for one vault file. Held in memory while unlocked so the file can be sealed again. */
class VaultKey internal constructor(internal val header: Header, internal val key: SecretKeySpec)

/** Argon2id cost, written into the header so a file keeps opening after the defaults change. */
internal data class Header(val memoryKib: Int, val iterations: Int, val parallelism: Int, val salt: ByteArray, val noncePrefix: ByteArray) {
    fun bytes(): ByteArray =
        ByteBuffer.allocate(MAGIC.size + 12 + salt.size + noncePrefix.size).put(MAGIC)
            .putInt(memoryKib).putInt(iterations).putInt(parallelism).put(salt).put(noncePrefix).array()
}

private val MAGIC = "PAVAULT1".toByteArray()
private const val SALT_BYTES = 16
private const val NONCE_PREFIX_BYTES = 8
private const val CHUNK_BYTES = 1 shl 20
private const val TAG_BITS = 128

/**
 * The database as it rests on disk: AES-256-GCM in 1 MiB chunks under an Argon2id key. Every chunk is authenticated
 * together with the header, its position and whether it is the last, so a changed, reordered or truncated file fails to open.
 */
object SealedFile {
    // Argon2id, OWASP's second recommended setting; the user types the passphrase once per start.
    private const val MEMORY_KIB = 64 * 1024
    private const val ITERATIONS = 3
    private const val PARALLELISM = 1

    fun newKey(passphrase: CharArray, random: SecureRandom = SecureRandom()): VaultKey {
        val header = Header(MEMORY_KIB, ITERATIONS, PARALLELISM, random.bytes(SALT_BYTES), random.bytes(NONCE_PREFIX_BYTES))
        return VaultKey(header, derive(passphrase, header))
    }

    fun exists(file: Path): Boolean = Files.isRegularFile(file)

    /** Decrypts [file] into [target] and returns the key to seal it again. Throws [WrongPassphrase] if the passphrase is wrong. */
    fun open(file: Path, passphrase: CharArray, target: Path): VaultKey {
        DataInputStream(Files.newInputStream(file).buffered()).use { input ->
            val header = readHeader(input)
            val key = VaultKey(header, derive(passphrase, header))
            try {
                Files.newOutputStream(target, StandardOpenOption.CREATE, StandardOpenOption.TRUNCATE_EXISTING).use { out ->
                    decryptChunks(input, key, out)
                }
            } catch (e: Exception) {
                // No half-decrypted database is left in memory.
                Files.deleteIfExists(target)
                // A file cut short ends early; to the user it is the same as a wrong passphrase: it does not open.
                if (e is AEADBadTagException || e is EOFException) throw WrongPassphrase()
                throw e
            }
            return key
        }
    }

    /** Encrypts [source] to [file]. Written beside it and renamed over it, so a crash leaves the previous file whole. */
    fun seal(source: Path, file: Path, key: VaultKey) {
        val tmp = file.resolveSibling(file.fileName.toString() + ".tmp")
        Files.newInputStream(source).use { input ->
            FileOutputStream(tmp.toFile()).use { out ->
                encryptChunks(input, key, out)
                out.fd.sync()
            }
        }
        Files.move(tmp, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
    }

    private fun encryptChunks(input: InputStream, key: VaultKey, out: OutputStream) {
        val data = DataOutputStream(out.buffered())
        data.write(key.header.bytes())
        var index = 0L
        var current = input.readNBytes(CHUNK_BYTES)
        while (true) {
            val next = if (current.size == CHUNK_BYTES) input.readNBytes(CHUNK_BYTES) else ByteArray(0)
            val last = next.isEmpty()
            val sealed = cipher(Cipher.ENCRYPT_MODE, key, index, last).doFinal(current)
            data.writeInt(sealed.size)
            data.write(sealed)
            if (last) break
            current = next
            index++
        }
        data.flush()
    }

    private fun decryptChunks(input: DataInputStream, key: VaultKey, out: OutputStream) {
        var index = 0L
        while (true) {
            val length = input.readInt()
            require(length in TAG_BITS / 8..CHUNK_BYTES + TAG_BITS / 8) { "not a vault file" }
            val sealed = input.readNBytes(length)
            if (sealed.size != length) throw EOFException()
            // The last chunk is the one with nothing after it. A file cut short ends on a chunk sealed as not-last and fails here.
            val last = input.peek() == -1
            out.write(cipher(Cipher.DECRYPT_MODE, key, index, last).doFinal(sealed))
            if (last) break
            index++
        }
    }

    private fun cipher(mode: Int, key: VaultKey, index: Long, last: Boolean): Cipher {
        val nonce = ByteBuffer.allocate(12).put(key.header.noncePrefix).putInt(index.toInt()).array()
        val aad = ByteBuffer.allocate(key.header.bytes().size + 9).put(key.header.bytes()).putLong(index).put(if (last) 1 else 0).array()
        return Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(mode, key.key, GCMParameterSpec(TAG_BITS, nonce))
            updateAAD(aad)
        }
    }

    private fun readHeader(input: DataInputStream): Header {
        val magic = input.readNBytes(MAGIC.size)
        require(magic.contentEquals(MAGIC)) { "not a vault file" }
        val memory = input.readInt()
        val iterations = input.readInt()
        val parallelism = input.readInt()
        require(memory in 8..(1 shl 22) && iterations in 1..100 && parallelism in 1..16) { "not a vault file" }
        return Header(memory, iterations, parallelism, input.readNBytes(SALT_BYTES), input.readNBytes(NONCE_PREFIX_BYTES))
    }

    private fun derive(passphrase: CharArray, header: Header): SecretKeySpec {
        val params = Argon2Parameters.Builder(Argon2Parameters.ARGON2_id)
            .withVersion(Argon2Parameters.ARGON2_VERSION_13)
            .withMemoryAsKB(header.memoryKib).withIterations(header.iterations).withParallelism(header.parallelism)
            .withSalt(header.salt).build()
        val out = ByteArray(32)
        Argon2BytesGenerator().apply { init(params) }.generateBytes(passphrase, out)
        return SecretKeySpec(out, "AES")
    }

    private fun SecureRandom.bytes(n: Int) = ByteArray(n).also(::nextBytes)
}

private fun DataInputStream.peek(): Int {
    mark(1)
    val next = read()
    reset()
    return next
}
