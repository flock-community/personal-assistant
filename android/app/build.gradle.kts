plugins {
    id("com.android.application")
}

android {
    namespace = "community.flock.personalassistant"
    compileSdk = 36

    defaultConfig {
        applicationId = "community.flock.personalassistant"
        // 31: the vibrator manager, and a microphone foreground service as Android 14 and later require it.
        minSdk = 31
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    buildTypes {
        debug {
            // A development build installs beside the user's own app, with storage of its own: it never sees the
            // voice notes that wait in the real one.
            applicationIdSuffix = ".dev"
        }
        release {
            isMinifyEnabled = false
            // Sideloaded onto the user's own phone (ADR 0034): the debug key signs it, and no store sees it.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("androidx.work:work-runtime:2.9.1")
    testImplementation("junit:junit:4.13.2")
}
