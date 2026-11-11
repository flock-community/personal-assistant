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
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

fun Context.voiceNoteQueue(): VoiceNoteQueue = VoiceNoteQueue(File(filesDir, "voice-notes"))

/** The address of the assistant, entered once while the phone is unlocked. */
object Settings {
    private const val ADDRESS = "address"

    private fun preferences(context: Context) = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    fun address(context: Context): String? = preferences(context).getString(ADDRESS, null)

    fun setAddress(context: Context, address: String) {
        preferences(context).edit().putString(ADDRESS, address).apply()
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

    fun schedule(context: Context) {
        val work = WorkManager.getInstance(context)
        if (context.voiceNoteQueue().waiting().isEmpty()) {
            work.cancelUniqueWork(WHILE_WAITING)
            return
        }
        // The system runs scheduled work only on a network it has validated, and when it sees fit.
        val app = context.applicationContext
        thread(name = "send-voice-notes") {
            if (drain(app)) work.cancelUniqueWork(WHILE_WAITING)
        }
        work.enqueueUniqueWork(
            NOW,
            ExistingWorkPolicy.APPEND_OR_REPLACE,
            OneTimeWorkRequest.Builder(SendVoiceNotes::class.java).setConstraints(online).build(),
        )
        work.enqueueUniquePeriodicWork(
            WHILE_WAITING,
            ExistingPeriodicWorkPolicy.KEEP,
            PeriodicWorkRequest.Builder(SendVoiceNotes::class.java, 15, TimeUnit.MINUTES)
                .setConstraints(online)
                .build(),
        )
    }

    /** Sends what waits, oldest first, and stops at the first voice note the backend cannot take now. */
    @Synchronized
    fun drain(context: Context): Boolean {
        val queue = context.voiceNoteQueue()
        val address = Settings.address(context) ?: return false
        val uploader = Uploader(address)
        for (note in queue.waiting()) {
            when (uploader.send(note)) {
                Sent.ACKNOWLEDGED -> queue.delete(note)
                Sent.REFUSED -> queue.refuse(note)
                Sent.LATER -> return false
            }
            Recording.queueChanged()
        }
        return true
    }
}

class SendVoiceNotes(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
    override fun doWork(): Result {
        if (Uploads.drain(applicationContext)) {
            WorkManager.getInstance(applicationContext).cancelUniqueWork(Uploads.WHILE_WAITING)
        }
        // Never Result.retry(): the periodic work is the retry, at a period that does not grow.
        return Result.success()
    }
}
