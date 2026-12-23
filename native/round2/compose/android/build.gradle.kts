plugins {
    id("com.android.application")
    kotlin("plugin.compose")
}

android {
    namespace = "nz.turbo.compose"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "nz.turbo.compose"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "2.0"
    }
    signingConfigs {
        // a throwaway key for these test apps only, so that a new build installs over the old one
        getByName("debug") { storeFile = rootProject.file("../test-signing.keystore") }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    // one processor type per build: arm64 for phones, -Pabi=x86_64 for the emulator in CI
    splits { abi { isEnable = true; reset(); include((findProperty("abi") ?: "arm64-v8a").toString()) } }
}

dependencies {
    implementation(project(":shared"))
    implementation("androidx.activity:activity-compose:1.11.0")
}
