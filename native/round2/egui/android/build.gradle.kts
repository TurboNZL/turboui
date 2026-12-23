// Wraps the Rust library (built into src/main/jniLibs by cargo-ndk) in an APK. There is no Java: Android's NativeActivity loads it.
plugins { id("com.android.application") version "9.5.3" }

android {
    namespace = "nz.turbo.egui"
    compileSdk = 36
    defaultConfig {
        applicationId = "nz.turbo.egui"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "2.0"
    }
    signingConfigs { getByName("debug") { storeFile = file("../../test-signing.keystore") } }
    buildTypes { release { signingConfig = signingConfigs.getByName("debug") } }
}
