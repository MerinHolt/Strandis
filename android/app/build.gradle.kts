import org.gradle.api.GradleException

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

val signingKeys = listOf(
    "STRANDIS_KEYSTORE_PATH",
    "STRANDIS_KEYSTORE_PASSWORD",
    "STRANDIS_KEY_ALIAS",
    "STRANDIS_KEY_PASSWORD",
)
val signingValues = signingKeys.associateWith { key ->
    System.getenv(key)?.takeIf { it.isNotBlank() }
}
val hasReleaseSigning = signingValues.values.all { it != null }
val requestedTasks = gradle.startParameter.taskNames
val releaseRequested = requestedTasks.any { task ->
    val name = task.substringAfterLast(':').lowercase()
    if (name.contains("test")) return@any false
    name.contains("release") || name == "build" || name == "assemble" || name == "bundle"
}

if (releaseRequested && !hasReleaseSigning) {
    val missing = signingKeys.filter { signingValues[it] == null }.joinToString(", ")
    throw GradleException(
        "Release signing environment is incomplete. Missing: $missing. " +
            "Run tools/android-build.ps1 or export the STRANDIS_* signing variables.",
    )
}

val releaseKeystore = signingValues["STRANDIS_KEYSTORE_PATH"]?.let { file(it) }
if (releaseRequested && releaseKeystore != null && !releaseKeystore.isFile) {
    throw GradleException("Release keystore does not exist: ${releaseKeystore.absolutePath}")
}
val releaseSigningConfigured = hasReleaseSigning && releaseKeystore?.isFile == true

// Abbreviated task names bypass the start-parameter check above, so guard the
// resolved task graph as well. Unit test tasks are excluded: they never need
// the release signing key.
val releasePackagingTaskPattern = Regex(
    "^(assembleRelease|bundleRelease|packageRelease|packageReleaseBundle|" +
        "packageReleaseUniversalApk|installRelease|installReleaseUniversalApk|" +
        "signReleaseBundle)$",
)

gradle.taskGraph.whenReady {
    val needsReleaseSigning = allTasks.any { task ->
        val path = task.path
        if (!path.startsWith(":app:")) return@any false
        val name = task.name
        if (name.contains("Test")) return@any false
        releasePackagingTaskPattern.matches(name) && name.contains("Release")
    }
    if (needsReleaseSigning && !releaseSigningConfigured) {
        val missing = signingKeys.filter { signingValues[it] == null }.joinToString(", ")
        throw GradleException(
            "Release signing environment is incomplete for requested release tasks. Missing: $missing. " +
                "Run tools/android-build.ps1 or export the STRANDIS_* signing variables.",
        )
    }
}

fun parseStrictSemVer(raw: String): List<Int>? {
    val match = Regex("^(\\d{1,4})\\.(\\d{1,3})\\.(\\d{1,3})$").matchEntire(raw.trim()) ?: return null
    val parts = match.groupValues.drop(1).map { it.toIntOrNull() ?: return null }
    if (parts.any { it < 0 }) return null
    return parts
}

fun versionCodeFromName(raw: String): Int? {
    val parts = parseStrictSemVer(raw) ?: return null
    val major = parts[0]
    val minor = parts[1]
    val patch = parts[2]
    if (minor > 999 || patch > 999) return null
    val value = major.toLong() * 1_000_000L + minor.toLong() * 1_000L + patch.toLong()
    if (value <= 0L || value > Int.MAX_VALUE.toLong()) return null
    return value.toInt()
}

val defaultVersionName = "0.1.0"
val requestedVersionName = System.getenv("STRANDIS_VERSION_NAME")?.trim().orEmpty().removePrefix("v")
val resolvedVersionName = if (requestedVersionName.isNotEmpty() && parseStrictSemVer(requestedVersionName) != null) {
    requestedVersionName
} else {
    defaultVersionName
}
val requestedVersionCode = System.getenv("STRANDIS_VERSION_CODE")?.trim()?.toIntOrNull()
val resolvedVersionCode = if (requestedVersionCode != null && requestedVersionCode > 0) {
    requestedVersionCode
} else {
    versionCodeFromName(resolvedVersionName) ?: 1000
}

val defaultGithubRepo = "MerinHolt/Strandis"
val repoSegmentPattern = Regex("^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$")

fun isValidRepoSegment(segment: String): Boolean {
    if (segment.isEmpty()) return false
    if (segment.contains("..")) return false
    if (segment.startsWith(".") || segment.endsWith(".")) return false
    return repoSegmentPattern.matches(segment)
}

fun isValidRepoSlug(slug: String): Boolean {
    val segments = slug.split("/")
    if (segments.size != 2) return false
    return segments.all { isValidRepoSegment(it) }
}

val requestedRepo = System.getenv("STRANDIS_GITHUB_REPO")?.trim().orEmpty()
val resolvedGithubRepo = if (isValidRepoSlug(requestedRepo)) requestedRepo else defaultGithubRepo
val escapedGithubRepo = resolvedGithubRepo.replace("\\", "\\\\").replace("\"", "\\\"")

android {
    namespace = "dev.strandis.controller"

    compileSdk {
        version = release(37)
    }

    defaultConfig {
        applicationId = "dev.strandis.controller"
        minSdk {
            version = release(26)
        }
        targetSdk {
            version = release(35)
        }
        versionCode = resolvedVersionCode
        versionName = resolvedVersionName
        buildConfigField("String", "GITHUB_REPO", "\"$escapedGithubRepo\"")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = releaseKeystore
                storePassword = signingValues.getValue("STRANDIS_KEYSTORE_PASSWORD")
                keyAlias = signingValues.getValue("STRANDIS_KEY_ALIAS")
                keyPassword = signingValues.getValue("STRANDIS_KEY_PASSWORD")
                enableV1Signing = false
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    buildTypes {
        getByName("release") {
            isDebuggable = false
            isMinifyEnabled = false
            isShrinkResources = false
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName("release")
            }
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }

    sourceSets {
        getByName("test") {
            resources.srcDir("../../protocol")
        }
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.conscrypt.android)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.zxing.core)
    testImplementation(libs.junit)
}
