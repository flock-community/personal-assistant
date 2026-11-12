import java.util.Properties

plugins {
    id("com.android.application")
}

// The upload key for Google Play lives outside the checkout. Point at another properties file with
// -PuploadKeyProperties=<path>. Without one, a release build is signed with the debug key, for sideloading (ADR 0034).
val uploadKeyProperties = file(
    providers.gradleProperty("uploadKeyProperties").orNull
        ?: "${System.getProperty("user.home")}/.android/personal-assistant-upload.properties"
)

android {
    namespace = "community.flock.personalassistant"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.tamrell.pa"
        // 31: the vibrator manager, and a microphone foreground service as Android 14 and later require it.
        minSdk = 31
        targetSdk = 36
        // Google Play refuses a bundle whose versionCode it has seen: raise it for every upload.
        versionCode = 1
        versionName = "0.1.0"
    }

    signingConfigs {
        if (uploadKeyProperties.exists()) {
            val key = Properties().apply { uploadKeyProperties.inputStream().use { load(it) } }
            create("upload") {
                storeFile = file(key.getProperty("storeFile"))
                storePassword = key.getProperty("storePassword")
                keyAlias = key.getProperty("keyAlias")
                keyPassword = key.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug {
            // A development build installs beside the user's own app, with storage of its own: it never sees the
            // voice notes that wait in the real one.
            applicationIdSuffix = ".dev"
        }
        release {
            isMinifyEnabled = false
            // The upload key when present, so that Google Play accepts the bundle; the debug key otherwise.
            signingConfig = signingConfigs.findByName("upload") ?: signingConfigs.getByName("debug")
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
