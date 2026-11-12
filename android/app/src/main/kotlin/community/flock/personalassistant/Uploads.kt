package community.flock.personalassistant

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequest
import androidx.work.PeriodicWorkRequest
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import java.io.File
import java.util.UUID
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

fun Context.voiceNoteQueue(): VoiceNoteQueue = VoiceNoteQueue(File(filesDir, "voice-notes"))

/** The settings of the app, changed only while the phone is unlocked. */
object Settings {
    private const val ADDRESS = "address"
    private const val THEME = "theme"
    private const val TRANSCRIPTION = "transcription"
    private const val LANGUAGE = "language"
    private const val ASSISTANT_NAME = "assistant-name"

    private fun preferences(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun address(context: Context): String? = preferences(context).getString(ADDRESS, null)

    fun setAddress(context: Context, address: String) {
        preferences(context).edit().putString(ADDRESS, address).apply()
    }

    /** The theme of the screen: a UI setting on this phone, as the web client keeps its own in localStorage. */
    fun theme(context: Context): HudTheme = HudTheme.resolve(preferences(context).getString(THEME, null))

    fun setTheme(context: Context, theme: HudTheme) {
        preferences(context).edit().putString(THEME, theme.key).apply()
    }

    /** The assistant's name (ADR 0035), as the client last told it; null until it has. */
    fun assistantName(context: Context): String? = preferences(context).getString(ASSISTANT_NAME, null)

    fun setAssistantName(context: Context, name: String) {
        preferences(context).edit().putString(ASSISTANT_NAME, name).apply()
    }

    /** Where a voice note becomes text: on the laptop, the default, or on this phone (ADR 0035). */
    fun transcription(context: Context): Transcription =
        Transcription.resolve(preferences(context).getString(TRANSCRIPTION, null))

    fun setTranscription(context: Context, transcription: Transcription) {
        preferences(context).edit().putString(TRANSCRIPTION, transcription.key).apply()
    }

    /** The language the phone transcribes in. */
    fun language(context: Context): SpeechLanguage = SpeechLanguage.resolve(preferences(context).getString(LANGUAGE, null))

    fun setLanguage(context: Context, language: SpeechLanguage) {
        preferences(context).edit().putString(LANGUAGE, language.tag).apply()
    }
}

/**
 * Drains the queue in the background, which ADR 0010 left to a native client: at once on a thread of the app, for the
 * usual case that the laptop is awake, and by scheduled work that outlives the app, every 15 minutes while a voice
 * note waits. The laptop sleeps for hours and a backoff would grow as long.
 */
object Uploads {
    private const val NOW = "send-voice-notes"
    const val WHILE_WAITING = "send-waiting-voice-notes"
    private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** One drain on a thread of the app at a time; a voice note saved meanwhile is picked up by that drain. */
    private val sending = AtomicBoolean(false)

    /** Orders "nothing waits, so stop the periodic work" against "a voice note was saved, so start it". */
    private val waitingLock = Any()

    fun schedule(context: Context) {
        val app = context.applicationContext
        val work = WorkManager.getInstance(app)
        synchronized(waitingLock) {
            if (app.voiceNoteQueue().waiting().isEmpty()) {
                work.cancelUniqueWork(WHILE_WAITING)
                return
            }
            work.enqueueUniquePeriodicWork(
                WHILE_WAITING,
                ExistingPeriodicWorkPolicy.KEEP,
                PeriodicWorkRequest.Builder(SendVoiceNotes::class.java, 15, TimeUnit.MINUTES)
                    .setConstraints(online)
                    .build(),
            )
        }
        // The system runs scheduled work only on a network it has validated, and when it sees fit.
        if (sending.compareAndSet(false, true)) {
            thread(name = "send-voice-notes") {
                try {
                    drain(app)
                } finally {
                    sending.set(false)
                }
            }
        }
        // KEEP: a drain that is already queued or running sends this voice note too.
        work.enqueueUniqueWork(
            NOW,
            ExistingWorkPolicy.KEEP,
            OneTimeWorkRequest.Builder(SendVoiceNotes::class.java).setConstraints(online).build(),
        )
    }

    /**
     * With transcription on the phone, transcribes the audio that waits first: the phone needs no laptop for that.
     * Then sends what waits, and stops the periodic work once nothing does.
     */
    @Synchronized
    fun drain(context: Context) {
        val queue = context.voiceNoteQueue()
        val onPhone = Settings.transcription(context) == Transcription.PHONE
        if (onPhone) {
            transcribeWaiting(queue, PhoneTranscriber(context, Settings.language(context))::transcribe, Recording::queueChanged)
        }
        val address = Settings.address(context) ?: return
        // On the phone, audio that is still there could not be transcribed now: it does not go to the laptop.
        sendWaiting(queue, Uploader(address)::send, Recording::queueChanged, sends = { !onPhone || it.isTranscript })
        synchronized(waitingLock) {
            if (queue.waiting().isEmpty()) WorkManager.getInstance(context).cancelUniqueWork(WHILE_WAITING)
        }
    }
}

/**
 * Sends each voice note that waits, oldest first, also those saved while it runs. A voice note the backend cannot
 * take now is passed over, so it does not hold back the ones after it; when the backend does not answer, the rest
 * waits too. Returns whether nothing waits any more.
 */
fun sendWaiting(
    queue: VoiceNoteQueue,
    send: (VoiceNote) -> Sent,
    changed: () -> Unit = {},
    sends: (VoiceNote) -> Boolean = { true },
): Boolean {
    val later = mutableSetOf<UUID>()
    while (true) {
        val note = queue.waiting().firstOrNull { it.id !in later && sends(it) } ?: break
        when (send(note)) {
            Sent.ACKNOWLEDGED -> queue.delete(note)
            Sent.REFUSED -> queue.refuse(note)
            Sent.LATER -> later += note.id
            Sent.UNREACHABLE -> return false
        }
        changed()
    }
    return queue.waiting().isEmpty()
}

class SendVoiceNotes(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
    override fun doWork(): Result {
        Uploads.drain(applicationContext)
        // Never Result.retry(): the periodic work is the retry, at a period that does not grow.
        return Result.success()
    }
}
