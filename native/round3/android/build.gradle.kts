plugins {
    id("com.android.application") version "9.5.3"
    kotlin("plugin.compose") version "2.4.21"
}

android {
    namespace = "nz.turbo.coretest"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "nz.turbo.coretest"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "3.0"
    }
    signingConfigs {
        // a throwaway key for these test apps only, so that a new build installs over the old one
        getByName("debug") { storeFile = rootProject.file("../../round2/test-signing.keystore") }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "keep.pro")
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    // the fonts are the ones the other painters use
    sourceSets { getByName("main") { assets.srcDirs("../../shared/fonts") } }
    // one processor type per build: arm64 for phones, -Pabi=x86_64 for the emulator in CI
    splits { abi { isEnable = true; reset(); include((findProperty("abi") ?: "arm64-v8a").toString()) } }
}

dependencies {
    implementation("org.jetbrains.compose.foundation:foundation:1.13.0")
    implementation("org.jetbrains.compose.ui:ui:1.13.0")
    implementation("org.jetbrains.compose.material3:material3:1.13.0")
    implementation("androidx.activity:activity-compose:1.11.0")
}
