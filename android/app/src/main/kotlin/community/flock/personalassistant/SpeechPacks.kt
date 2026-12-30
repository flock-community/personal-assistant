package community.flock.personalassistant

import android.content.Context
import android.content.Intent
import android.speech.ModelDownloadListener
import android.speech.RecognitionSupport
import android.speech.RecognitionSupportCallback
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Log
import java.util.Locale

/** Whether the phone holds the on-device speech pack for a language. */
enum class SpeechPack { INSTALLED, DOWNLOADING, AVAILABLE, UNSUPPORTED, NO_RECOGNISER }

/** The phone's speech packs, as the settings show them. Call these on the main thread. */
object SpeechPacks {
    fun check(context: Context, language: SpeechLanguage, result: (SpeechPack) -> Unit) {
        if (!OnDeviceSpeech.readsFiles || !SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) {
            return result(SpeechPack.NO_RECOGNISER)
        }
        val recognizer = SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        recognizer.checkRecognitionSupport(
            intent(language),
            context.mainExecutor,
            object : RecognitionSupportCallback {
                override fun onSupportResult(support: RecognitionSupport) {
                    recognizer.destroy()
                    // Language tags only: what the phone can transcribe, never what was said.
                    Log.i(
                        "Assistant",
                        "speech packs: installed ${support.installedOnDeviceLanguages}, " +
                            "downloading ${support.pendingOnDeviceLanguages}, " +
                            "available ${support.supportedOnDeviceLanguages}",
                    )
                    result(
                        when {
                            support.installedOnDeviceLanguages.matches(language) -> SpeechPack.INSTALLED
                            support.pendingOnDeviceLanguages.matches(language) -> SpeechPack.DOWNLOADING
                            support.supportedOnDeviceLanguages.matches(language) -> SpeechPack.AVAILABLE
                            else -> SpeechPack.UNSUPPORTED
                        },
                    )
                }

                override fun onError(error: Int) {
                    recognizer.destroy()
                    result(SpeechPack.UNSUPPORTED)
                }
            },
        )
    }

    /** Asks the phone to download the pack; [done] follows when it is on the phone or the download failed. */
    fun download(context: Context, language: SpeechLanguage, done: () -> Unit) {
        if (!OnDeviceSpeech.readsFiles || !SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) return done()
        val recognizer = SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
        if (!OnDeviceSpeech.reportsDownloads) {
            // Android 13 starts the download and says nothing more: the next check of the pack shows where it is.
            recognizer.triggerModelDownload(intent(language))
            recognizer.destroy()
            return done()
        }
        recognizer.triggerModelDownload(
            intent(language),
            context.mainExecutor,
            object : ModelDownloadListener {
                override fun onProgress(completedPercent: Int) = Unit

                override fun onSuccess() = finish()

                override fun onScheduled() = finish()

                override fun onError(error: Int) = finish()

                private fun finish() {
                    recognizer.destroy()
                    done()
                }
            },
        )
    }

    /** A pack for `nl` serves `nl-NL`: compare languages, and regions only when both name one. */
    private fun List<String>.matches(language: SpeechLanguage): Boolean {
        val wanted = Locale.forLanguageTag(language.tag)
        return any {
            val have = Locale.forLanguageTag(it)
            have.language == wanted.language && (have.country.isEmpty() || have.country == wanted.country)
        }
    }

    private fun intent(language: SpeechLanguage) = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
        putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
        putExtra(RecognizerIntent.EXTRA_LANGUAGE, language.tag)
    }
}
