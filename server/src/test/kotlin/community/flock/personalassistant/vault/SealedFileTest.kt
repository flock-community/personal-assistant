package community.flock.personalassistant.vault

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe
import io.kotest.matchers.shouldNotBe
import java.nio.file.Files
import java.nio.file.Path
import java.util.Random

class SealedFileTest : FunSpec() {
    private val dir: Path = Files.createTempDirectory("sealed-file-test")
    private val passphrase = "correct horse battery".toCharArray()

    private fun sealed(plain: ByteArray): Pair<Path, Path> {
        val source = dir.resolve("plain-${System.nanoTime()}").also { Files.write(it, plain) }
        val file = dir.resolve("sealed-${System.nanoTime()}")
        SealedFile.seal(source, file, SealedFile.newKey(passphrase))
        return source to file
    }

    private fun opened(file: Path, pass: CharArray = passphrase): ByteArray {
        val target = dir.resolve("out-${System.nanoTime()}")
        SealedFile.open(file, pass, target)
        return Files.readAllBytes(target)
    }

    init {
        test("a file of any size comes back as it went in") {
            listOf(0, 1, (1 shl 20) - 1, 1 shl 20, (1 shl 20) + 1, 2_500_000).forEach { size ->
                val plain = ByteArray(size).also(Random(size.toLong())::nextBytes)

                opened(sealed(plain).second) shouldBe plain
            }
        }

        test("the sealed file does not hold the plaintext") {
            val plain = "I have not told my manager about the job offer".repeat(50).toByteArray()
            val bytes = Files.readAllBytes(sealed(plain).second)

            String(bytes, Charsets.ISO_8859_1).contains("manager") shouldBe false
        }

        test("a wrong passphrase does not open it and leaves nothing decrypted behind") {
            val file = sealed("secret".toByteArray()).second
            val target = dir.resolve("wrong-out")

            shouldThrow<WrongPassphrase> { SealedFile.open(file, "not the passphrase".toCharArray(), target) }
            Files.exists(target) shouldBe false
        }

        test("a changed byte does not open") {
            val file = sealed(ByteArray(3000) { it.toByte() }).second
            val bytes = Files.readAllBytes(file).also { it[it.size - 20] = (it[it.size - 20] + 1).toByte() }
            Files.write(file, bytes)

            shouldThrow<WrongPassphrase> { opened(file) }
        }

        test("a file cut at a chunk boundary does not open") {
            val file = sealed(ByteArray(3 * (1 shl 20))).second
            val bytes = Files.readAllBytes(file)
            // header (8 + 12 + 16 + 8) + one chunk (4 + 1 MiB + 16 tag)
            Files.write(file, bytes.copyOf(44 + 4 + (1 shl 20) + 16))

            shouldThrow<WrongPassphrase> { opened(file) }
        }

        test("two seals of the same data differ, so equal data cannot be recognised") {
            val plain = "same".toByteArray()

            Files.readAllBytes(sealed(plain).second) shouldNotBe Files.readAllBytes(sealed(plain).second)
        }

        test("a file that is not a vault is refused") {
            val file = dir.resolve("junk").also { Files.write(it, "SQLite format 3\u0000".toByteArray()) }

            shouldThrow<IllegalArgumentException> { opened(file) }
        }
    }
}
