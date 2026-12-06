// The Android app: the same core as the phone's and the desktop's (crates/airband-radio), drawn with Compose.
// scripts/build-android.sh builds the core for Android and generates its Kotlin module before Gradle runs.
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
        // Huawei's Gradle plugin and its push library, for the build without Google's services
        maven("https://developer.huawei.com/repo/")
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        maven("https://developer.huawei.com/repo/")
    }
}
rootProject.name = "Airband"
include(":app")
