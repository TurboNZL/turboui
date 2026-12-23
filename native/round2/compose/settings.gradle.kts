pluginManagement {
    repositories { google(); mavenCentral(); gradlePluginPortal() }
}
dependencyResolutionManagement {
    repositories { google(); mavenCentral() }
}
rootProject.name = "turbo-compose"
// the Android app needs an Android SDK, which a desktop-only build does not have
include(":shared", ":desktop")
if (System.getenv("ANDROID_HOME") != null) include(":android")
