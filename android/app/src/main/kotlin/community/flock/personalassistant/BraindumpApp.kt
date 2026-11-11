package community.flock.personalassistant

import android.app.Application

class BraindumpApp : Application() {
    override fun onCreate() {
        super.onCreate()
        // A new process records nothing yet, so a recording that was cut off is safe to pick up.
        voiceNoteQueue().recover()
        Uploads.schedule(this)
    }
}
