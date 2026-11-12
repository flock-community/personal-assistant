package community.flock.personalassistant

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.IBinder
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.VibratorManager
import android.util.Log
import java.io.File
import java.time.Instant
import kotlin.concurrent.thread

/**
 * Records one voice note. A foreground service, so the recording goes on while the screen is off and the phone is in
 * a pocket. The samples go to a file in the queue as they come; the audio is nowhere else (ADR 0034).
 */
class RecordingService : Service() {
    @Volatile
    private var stopping = false

    @Volatile
    private var keep = true
    private var recorder: Thread? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            START -> start()
            STOP -> finish(keep = true)
            DISCARD -> finish(keep = false)
            // The system restarted the service without a command: there is nothing to go on with.
            else -> if (recorder == null) stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun start() {
        if (recorder != null) return
        try {
            startForeground(NOTIFICATION, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
        } catch (e: Exception) {
            // The system refuses a microphone service that no visible screen started. No part of a note is in this.
            Log.w(TAG, "could not start the recording service: ${e.javaClass.simpleName}")
            fail()
            return
        }
        val audio = microphone()
        if (audio == null) {
            fail()
            return
        }
        val queue = voiceNoteQueue()
        val part = queue.begin(Instant.now())
        stopping = false
        keep = true
        Recording.set(Recording.State.Active(SystemClock.elapsedRealtime()))
        buzz(START_BUZZ)
        recorder = thread(name = "voice-note") { record(audio, part, queue) }
    }

    private fun record(audio: AudioRecord, part: File, queue: VoiceNoteQueue) {
        var recorded = false
        try {
            WavWriter(part).use { wav ->
                val samples = ByteArray(BUFFER_BYTES)
                audio.startRecording()
                while (!stopping && wav.dataBytes < MAX_BYTES) {
                    val read = audio.read(samples, 0, samples.size)
                    if (read < 0) break
                    wav.write(samples, read)
                }
                recorded = wav.dataBytes > 0
            }
        } catch (e: Exception) {
            Log.w(TAG, "recording stopped early: ${e.javaClass.simpleName}")
        } finally {
            runCatching { audio.stop() }
            audio.release()
        }
        val saved = if (keep) queue.commit(part) != null else false.also { part.delete() }
        val onPhone = saved && Settings.transcription(this) == Transcription.PHONE
        if (onPhone) {
            mainExecutor.execute {
                buzz(STOP_BUZZ)
                Recording.set(Recording.State.Transcribing)
                getSystemService(NotificationManager::class.java).notify(NOTIFICATION, notification(transcribing = true))
            }
            // Now, while the service is in the foreground: the recogniser may refuse an app in the background. What it
            // cannot do now, a drain of the queue tries again.
            transcribeWaiting(queue, PhoneTranscriber(this, Settings.language(this))::transcribe, Recording::queueChanged)
        }
        mainExecutor.execute {
            recorder = null
            if (!onPhone) buzz(STOP_BUZZ)
            Recording.set(
                when {
                    !keep -> Recording.State.Discarded
                    saved -> Recording.State.Saved
                    recorded -> Recording.State.Failed
                    else -> Recording.State.Discarded
                },
            )
            if (saved) Uploads.schedule(this)
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
    }

    private fun finish(keep: Boolean) {
        if (recorder == null) {
            stopSelf()
            return
        }
        this.keep = keep
        stopping = true
    }

    private fun fail() {
        Recording.set(Recording.State.Failed)
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    // The permission is checked on the line above the constructor.
    @SuppressLint("MissingPermission")
    private fun microphone(): AudioRecord? {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return null
        val minimum = AudioRecord.getMinBufferSize(
            Wav.SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minimum <= 0) return null
        val audio = try {
            // VOICE_RECOGNITION: the microphone as speech recognition wants it, without the processing for calls.
            AudioRecord(
                MediaRecorder.AudioSource.VOICE_RECOGNITION,
                Wav.SAMPLE_RATE,
                AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT,
                maxOf(minimum, BUFFER_BYTES) * 4,
            )
        } catch (_: IllegalArgumentException) {
            return null
        }
        if (audio.state != AudioRecord.STATE_INITIALIZED) {
            audio.release()
            return null
        }
        return audio
    }

    private fun notification(transcribing: Boolean = false): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.channel_recording), NotificationManager.IMPORTANCE_LOW),
        )
        val open = PendingIntent.getActivity(
            this,
            0,
            // Not the assist action: Voice notes shows, and the recording goes on.
            Intent(this, MainActivity::class.java).putExtra(MainActivity.EXTRA_TAB, MainActivity.Tab.VOICE_NOTES.name),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val stop = PendingIntent.getService(this, 1, command(this, STOP), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_mic)
            .setContentTitle(getString(if (transcribing) R.string.notification_transcribing else R.string.notification_recording))
            .setContentIntent(open)
            .setOngoing(true)
            .setUsesChronometer(!transcribing)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .apply { if (!transcribing) addAction(Notification.Action.Builder(null, getString(R.string.stop), stop).build()) }
            .build()
    }

    private fun buzz(pattern: LongArray) {
        val vibrator = getSystemService(VibratorManager::class.java).defaultVibrator
        vibrator.vibrate(VibrationEffect.createWaveform(pattern, -1))
    }

    override fun onDestroy() {
        // The recorder thread sees the flag, finishes the file and keeps it.
        stopping = true
        super.onDestroy()
    }

    companion object {
        private const val TAG = "Braindump"
        private const val START = "start"
        private const val STOP = "stop"
        private const val DISCARD = "discard"
        private const val CHANNEL = "recording"
        private const val NOTIFICATION = 1
        private const val BUFFER_BYTES = 3_200 // a tenth of a second

        // The backend takes 64 MiB. 25 minutes is 48 MB.
        private const val MAX_BYTES = 25L * 60 * Wav.BYTES_PER_SECOND

        // One buzz for started, two for stopped: the user is not looking at the screen.
        private val START_BUZZ = longArrayOf(0, 60)
        private val STOP_BUZZ = longArrayOf(0, 40, 90, 40)

        private fun command(context: Context, action: String) =
            Intent(context, RecordingService::class.java).setAction(action)

        fun start(context: Context) {
            context.startForegroundService(command(context, START))
        }

        fun stop(context: Context) {
            context.startService(command(context, STOP))
        }

        fun discard(context: Context) {
            context.startService(command(context, DISCARD))
        }
    }
}
