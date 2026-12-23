plugins {
    kotlin("multiplatform")
    kotlin("plugin.compose")
    id("org.jetbrains.compose")
}

val android = System.getenv("ANDROID_HOME") != null
if (android) apply(plugin = "com.android.kotlin.multiplatform.library")

kotlin {
    jvm()
    if (android) {
        extensions.configure<com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget> {
            namespace = "nz.turbo.compose.shared"
            compileSdk { version = release(37) { minorApiLevel = 2 } }
            minSdk = 26
            androidResources { enable = true }
        }
    }
    sourceSets {
        commonMain.dependencies {
            api("org.jetbrains.compose.runtime:runtime:1.13.0")
            api("org.jetbrains.compose.foundation:foundation:1.13.0")
            api("org.jetbrains.compose.ui:ui:1.13.0")
            api("org.jetbrains.compose.material3:material3:1.13.0")
            implementation("org.jetbrains.compose.components:components-resources:1.13.0")
            implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
        }
    }
}

compose.resources { packageOfResClass = "turbo.res" }
