plugins {
    id("com.android.application") version "9.5.1"
    id("org.jetbrains.kotlin.plugin.compose") version "2.3.21" apply false
}
android {
    namespace = "dev.kkaepkit.r0"
    compileSdk = 36
    // Lab-only APK. No publishing credentials or product signing configuration.
    buildTypes.getByName("release") {
        signingConfig = signingConfigs.getByName("debug")
    }
    defaultConfig {
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "0.1"
    }
}
