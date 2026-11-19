package community.flock.personalassistant

import android.content.Context
import android.content.Intent
import android.media.AudioFormat
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Log
import java.io.IOException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import kotlin.concurrent.thread

/** Where a voice note becomes text (ADR 0035). The laptop is the default, as ADR 0034 decided. */
enum class Transcription(val key: String) {
    LAPTOP("laptop"),
    PHONE("phone"),
    ;

    companion object {
        fun resolve(stored: String?): Transcription = entries.firstOrNull { it.key == stored } ?: LAPTOP
    }
}

/** The languages the phone transcribes in. One per voice note: the on-device recogniser takes one. */
enum class SpeechLanguage(val tag: String, val label: Int) {
    DUTCH("nl-NL", R.string.language_dutch),
    ENGLISH("en-US", R.string.language_english),
    ;

    companion object {
        fun resolve(stored: String?): SpeechLanguage = entries.firstOrNull { it.tag == stored } ?: DUTCH
    }
}

/** What came of transcribing one voice note on the phone. */
sealed interface Transcribed {
    data class Text(val text: String) : Transcribed

    /** The phone could not make text of it now: busy, or not allowed in the background. Try again later. */
    data object Later : Transcribed

    /** The phone cannot make text of it: no speech pack, or nothing it recognised. Keep it for the user. */
    data object Failed : Transcribed
}

/**
 * What the phone's own recogniser can do depends on the Android it runs on, and the app installs from Android 12 on.
 * Before Android 13 the recogniser reads the microphone only, not a recorded file, and cannot say which languages it
 * has: the phone then does not transcribe, and the settings say so.
 */
object OnDeviceSpeech {
    /** Android 13: a recorded file as the audio source, a segmented session, and the question which packs there are. */
    val readsFiles: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU

    /** Android 14: the download of a pack says when it is done. */
    val reportsDownloads: Boolean get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
}

/** One transcription at a time: the recorder and a drain of the queue both transcribe what waits. */
private val transcribing = Any()

/**
 * Transcribes each voice note whose audio waits, oldest first. Its transcript takes its place in the queue and its
 * audio is deleted; one the phone cannot transcribe is set aside for the user, and stays on the phone. When the phone
 * cannot transcribe now, the rest waits too.
 */
fun transcribeWaiting(queue: VoiceNoteQueue, transcribe: (VoiceNote) -> Transcribed, changed: () -> Unit = {}) {
    synchronized(transcribing) {
        while (true) {
            val note = queue.audio().firstOrNull() ?: return
            when (val result = transcribe(note)) {
                is Transcribed.Text ->
                    if (result.text.isBlank() || queue.transcribed(note, result.text.trim()) == null) queue.setAside(note)
                Transcribed.Failed -> queue.setAside(note)
                Transcribed.Later -> return
            }
            changed()
        }
    }
}

/**
 * Transcribes a voice note with the phone's on-device recogniser, which never sends the audio off the phone. It reads
 * the recorded file, not the microphone, in one segmented session, so a pause does not end it. Call it off the main
 * thread: it waits for the recogniser, which runs on the main thread.
 */
class PhoneTranscriber(context: Context, private val language: SpeechLanguage) {
    private val context = context.applicationContext
    private val main = Handler(Looper.getMainLooper())

    fun transcribe(note: VoiceNote): Transcribed {
        check(Looper.myLooper() != Looper.getMainLooper()) { "transcribe off the main thread" }
        if (!OnDeviceSpeech.readsFiles || !SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) return Transcribed.Failed
        val outcome = CompletableFuture<Transcribed>()
        val (source, sink) = ParcelFileDescriptor.createPipe()
        var recognizer: SpeechRecognizer? = null
        main.post {
            try {
                recognizer = SpeechRecognizer.createOnDeviceSpeechRecognizer(context).apply {
                    setRecognitionListener(Listener(outcome))
                    startListening(intent(language).apply {
                        putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, source)
                        putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
                        putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1)
                        putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, Wav.SAMPLE_RATE)
                        putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE)
                        putExtra(RecognizerIntent.EXTRA_ENABLE_FORMATTING, RecognizerIntent.FORMATTING_OPTIMIZE_QUALITY)
                    })
                }
            } catch (e: Exception) {
                Log.w(TAG, "could not start the recogniser: ${e.javaClass.simpleName}")
                outcome.complete(Transcribed.Later)
            }
        }
        // The samples after the header, as the recogniser reads them; the pipe holds it back to its pace.
        thread(name = "transcription-feed") {
            try {
                ParcelFileDescriptor.AutoCloseOutputStream(sink).use { out ->
                    note.file.inputStream().use { wav ->
                        // Not skipNBytes, which Android 13 lacks. A file's stream skips what it is asked to.
                        var header = Wav.HEADER_BYTES.toLong()
                        while (header > 0) header -= wav.skip(header).also { if (it <= 0) return@thread }
                        wav.copyTo(out)
                    }
                }
            } catch (_: IOException) {
                // The recogniser stopped reading: its listener says why.
            }
        }
        // A recogniser reads faster than speech, but give it the length of the recording and a minute more.
        val seconds = note.file.length() / Wav.BYTES_PER_SECOND + 60
        val result = try {
            outcome.get(seconds, TimeUnit.SECONDS)
        } catch (_: TimeoutException) {
            Log.w(TAG, "the recogniser did not finish")
            Transcribed.Later
        }
        main.post { recognizer?.destroy() }
        source.close()
        return result
    }

    /** Collects the text of each segment; nothing of what was said is logged. */
    private class Listener(private val outcome: CompletableFuture<Transcribed>) : RecognitionListener {
        private val text = StringBuilder()

        private fun add(results: Bundle) {
            val best = results.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.trim()
            if (!best.isNullOrEmpty()) {
                if (text.isNotEmpty()) text.append(' ')
                text.append(best)
            }
        }

        private fun finish() {
            outcome.complete(if (text.isBlank()) Transcribed.Failed else Transcribed.Text(text.toString()))
        }

        override fun onSegmentResults(segmentResults: Bundle) = add(segmentResults)

        override fun onEndOfSegmentedSession() = finish()

        override fun onResults(results: Bundle) {
            add(results)
            finish()
        }

        override fun onError(error: Int) {
            Log.w(TAG, "the recogniser stopped with error $error")
            when (error) {
                // The end of the audio, after some text: what was heard is the transcript.
                SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> finish()
                SpeechRecognizer.ERROR_RECOGNIZER_BUSY,
                SpeechRecognizer.ERROR_SERVER_DISCONNECTED,
                SpeechRecognizer.ERROR_TOO_MANY_REQUESTS,
                SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS,
                SpeechRecognizer.ERROR_CLIENT,
                -> outcome.complete(Transcribed.Later)
                else -> outcome.complete(Transcribed.Failed)
            }
        }

        override fun onReadyForSpeech(params: Bundle?) = Unit

        override fun onBeginningOfSpeech() = Unit

        override fun onRmsChanged(rmsdB: Float) = Unit

        override fun onBufferReceived(buffer: ByteArray?) = Unit

        override fun onEndOfSpeech() = Unit

        override fun onPartialResults(partialResults: Bundle?) = Unit

        override fun onEvent(eventType: Int, params: Bundle?) = Unit
    }

    companion object {
        private const val TAG = "Assistant"

        private fun intent(language: SpeechLanguage) = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, language.tag)
            putExtra(RecognizerIntent.EXTRA_PREFER_OFFLINE, true)
        }
    }
}
