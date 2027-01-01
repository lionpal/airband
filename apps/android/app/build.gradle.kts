import java.util.Properties
import groovy.json.JsonSlurper

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "dev.airband.app"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.airband.app"
        // Android 8: the oldest the core's TLS and the app's audio need
        minSdk = 26
        targetSdk = 36
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        versionCode = 3
        versionName = "1.3"
        // the core is built for real phones (arm64) and for the emulator on a PC (x86_64)
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    // One app, two builds that differ only in what wakes the phone: Google's push (Firebase) for the Play
    // Store, Huawei's (Push Kit) for AppGallery, where phones have no Google services
    flavorDimensions += "store"
    productFlavors {
        create("play") {
            dimension = "store"
            // the Firebase project the phone registers with, read from the google-services.json that
            // local.properties names as `firebase.config` (kept out of the repository). Without it the build has
            // no push: the app runs, and the computers reach it only while it is open
            val firebase = firebaseOptions()
            for (k in listOf("apiKey", "appId", "projectId", "senderId")) buildConfigField("String", "FIREBASE_" + k.uppercase(), "\"" + (firebase[k] ?: "") + "\"")
        }
        create("huawei") { dimension = "store" }
    }

    sourceSets {
        getByName("main") {
            // what scripts/build-android.sh made: the core's Kotlin module and its libraries
            java.srcDir("../Generated/kotlin")
            jniLibs.srcDir("../Generated/jniLibs")
        }
    }

    // Point this at the publisher's private properties file, outside the checkout.
    val signingFile = providers.gradleProperty("airbandSigningProperties")
        .orElse(providers.environmentVariable("AIRBAND_SIGNING_PROPERTIES"))
    val upload = signingFile.orNull?.let { path ->
        val source = rootProject.file(path)
        val keys = Properties().apply { source.inputStream().use { load(it) } }
        signingConfigs.create("upload") {
            storeFile = source.parentFile.resolve(keys.getProperty("storeFile"))
            storePassword = keys.getProperty("storePassword")
            keyAlias = keys.getProperty("keyAlias")
            keyPassword = keys.getProperty("keyPassword")
        }
    }
    buildTypes {
        // `-PsecondCopy`: a debug build installed beside the first, with its own pairings, to try the demo on a
        // phone that is paired already
        getByName("debug") { if (project.hasProperty("secondCopy")) applicationIdSuffix = ".second" }
        getByName("release") {
            signingConfig = upload
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        // the release build signed with the debug key: to install and time what a phone from the store runs
        create("profile") {
            initWith(getByName("release"))
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true; buildConfig = true }
    packaging { jniLibs { useLegacyPackaging = false } }
}

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

// the core's records are values the app never changes: a screen drawn from one is drawn again only when it differs
composeCompiler { stabilityConfigurationFiles.add(layout.projectDirectory.file("compose-stability.conf")) }

dependencies {
    // how the core's Kotlin module calls into it
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    val compose = platform("androidx.compose:compose-bom:2025.06.01")
    implementation(compose)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.1")
    implementation("androidx.lifecycle:lifecycle-process:2.9.1")
    implementation("androidx.core:core-ktx:1.16.0")
    // the pairing code, read from the camera on the phone itself: no Google service, so Huawei phones read it too
    implementation("androidx.camera:camera-camera2:1.4.2")
    implementation("androidx.camera:camera-lifecycle:1.4.2")
    implementation("androidx.camera:camera-view:1.4.2")
    implementation("com.google.zxing:core:3.5.3")
    implementation("androidx.exifinterface:exifinterface:1.3.7")
    // a video he attaches made smaller, and trimmed, before it is sent (Attach.kt): the system's codecs, no Google service
    implementation("androidx.media3:media3-transformer:1.8.0")
    implementation("androidx.media3:media3-effect:1.8.0")
    implementation("androidx.media3:media3-common:1.8.0")
    // Google's push, in the Play build alone: set up by hand from the options above, so no Google plugin
    "playImplementation"("com.google.firebase:firebase-messaging:24.1.2")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test:runner:1.6.2")
    debugImplementation("androidx.compose.ui:ui-tooling")
    implementation("androidx.compose.ui:ui-tooling-preview")
}

// Google Play rejects Android Auto declarations for apps outside supported car categories: fail any Play build
// if the final merged manifest (including entries merged from libraries) contains a car or automotive entry.
val forbiddenCarManifestMarkers = listOf(
    "com.google.android.gms.car",
    "automotive_app_desc",
    "android.hardware.type.automotive",
    "androidx.car",
    "CarAppService",
    "android.car.",
)
tasks.configureEach {
    val isPlayManifestTask = name.startsWith("process") && name.contains("Play") && name.contains("Manifest")
    if (isPlayManifestTask) {
        doLast {
            val manifests = outputs.files.asFileTree.matching { include("**/AndroidManifest.xml") }.files
            if (manifests.isEmpty()) {
                throw GradleException("$name produced no AndroidManifest.xml to verify against car entries")
            }
            for (manifest in manifests) {
                val text = manifest.readText()
                val found = forbiddenCarManifestMarkers.filter { text.contains(it, ignoreCase = true) }
                if (found.isNotEmpty()) {
                    throw GradleException("Merged Play manifest ${manifest.path} contains forbidden Android Auto / car entry: ${found.joinToString()}")
                }
            }
        }
    }
}

/// The options the Play build gives Firebase, from the google-services.json local.properties names as `firebase.config`;
/// empty when there is none.
fun firebaseOptions(): Map<String, String> {
    val local = Properties()
    rootProject.file("local.properties").takeIf { it.exists() }?.reader()?.use { local.load(it) }
    val file = local.getProperty("firebase.config")?.let { rootProject.file(it) }?.takeIf { f -> f.exists() } ?: return emptyMap()
    @Suppress("UNCHECKED_CAST")
    val json = JsonSlurper().parse(file) as Map<String, Any?>
    val project = json["project_info"] as Map<String, Any?>
    val client = (json["client"] as List<Map<String, Any?>>).first { ((it["client_info"] as Map<String, Any?>)["android_client_info"] as Map<String, Any?>)["package_name"] == "dev.airband.app" }
    return mapOf(
        "apiKey" to ((client["api_key"] as List<Map<String, Any?>>).first()["current_key"] as String),
        "appId" to ((client["client_info"] as Map<String, Any?>)["mobilesdk_app_id"] as String),
        "projectId" to (project["project_id"] as String),
        "senderId" to (project["project_number"] as String),
    )
}
