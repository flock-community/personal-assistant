package community.flock.personalassistant

import java.io.Closeable
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** The one format a voice note has: what Whisper reads without conversion. */
object Wav {
    const val SAMPLE_RATE = 16_000
    const val HEADER_BYTES = 44
    private const val CHANNELS = 1
    private const val BITS = 16
    const val BYTES_PER_SECOND = SAMPLE_RATE * CHANNELS * BITS / 8

    fun header(dataBytes: Long): ByteArray =
        ByteBuffer.allocate(HEADER_BYTES).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray(Charsets.US_ASCII))
            putInt((dataBytes + HEADER_BYTES - 8).toInt())
            put("WAVE".toByteArray(Charsets.US_ASCII))
            put("fmt ".toByteArray(Charsets.US_ASCII))
            putInt(16)
            putShort(1) // PCM
            putShort(CHANNELS.toShort())
            putInt(SAMPLE_RATE)
            putInt(BYTES_PER_SECOND)
            putShort((CHANNELS * BITS / 8).toShort())
            putShort(BITS.toShort())
            put("data".toByteArray(Charsets.US_ASCII))
            putInt(dataBytes.toInt())
        }.array()

    /**
     * Writes the sizes the header of [file] should carry for the samples that are in it. A recording that was cut
     * off, by a crash or a dead battery, has a header that still says it is empty.
     */
    fun repair(file: File) {
        RandomAccessFile(file, "rw").use { wav ->
            val dataBytes = (wav.length() - HEADER_BYTES).coerceAtLeast(0)
            wav.seek(0)
            wav.write(header(dataBytes - dataBytes % 2))
        }
    }
}

/** Writes samples to [file] as they come, so what was said before a crash is on disk. */
class WavWriter(private val file: File) : Closeable {
    private val out = RandomAccessFile(file, "rw").apply {
        setLength(0)
        write(Wav.header(0))
    }

    var dataBytes = 0L
        private set

    fun write(samples: ByteArray, length: Int) {
        out.write(samples, 0, length)
        dataBytes += length
    }

    override fun close() {
        out.seek(0)
        out.write(Wav.header(dataBytes))
        out.close()
    }
}
