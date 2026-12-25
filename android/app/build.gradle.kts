plugins {
    id("com.android.application")
}

// The build image holds Media3's FFmpeg audio decoders (ADR-0057 §1): their Java
// sources, the libraries and the licences that must ship with them.
val ffmpeg: File = providers.environmentVariable("MEDIA3_FFMPEG").orNull
    ?.let { File(it) }
    ?.takeIf { dir -> listOf("java", "jniLibs", "licenses").all { dir.resolve(it).isDirectory } }
    ?: throw GradleException(
        "MEDIA3_FFMPEG must name Media3's FFmpeg decoders (java/, jniLibs/, licenses/). " +
            "The Android build image sets it; build inside that image.",
    )

/** Puts the licences under `licenses/` in the APK's assets. */
abstract class PackLicenses : DefaultTask() {
    @get:InputDirectory abstract val from: DirectoryProperty

    @get:InputFile abstract val torrentEngine: RegularFileProperty

    @get:OutputDirectory abstract val into: DirectoryProperty

    @get:javax.inject.Inject abstract val files: FileSystemOperations

    @TaskAction
    fun pack() {
        files.sync {
            from(this@PackLicenses.from)
            from(this@PackLicenses.torrentEngine) { into("torrent-engine") }
            into(this@PackLicenses.into.dir("licenses"))
        }
    }
}

val packLicenses = tasks.register<PackLicenses>("packLicenses") {
    from.set(ffmpeg.resolve("licenses"))
    // Every Go module the Torrent engine links (crates/host-torrent/licenses.sh).
    torrentEngine.set(layout.projectDirectory.file("../../crates/host-torrent/engine/THIRD-PARTY.md"))
}

/** Puts the window's client, as `pnpm build` left it, under `client/` in the APK's assets. */
abstract class PackClient : DefaultTask() {
    @get:Internal abstract val from: DirectoryProperty

    @get:InputFiles abstract val files: ConfigurableFileCollection

    @get:OutputDirectory abstract val into: DirectoryProperty

    @get:javax.inject.Inject abstract val copy: FileSystemOperations

    @TaskAction
    fun pack() {
        // Without it Full mode would be a blank screen.
        if (!from.file("index.html").get().asFile.isFile) {
            throw GradleException("No APK: the window's client is not built. Run `pnpm build` first.")
        }
        copy.sync {
            from(this@PackClient.from)
            into(this@PackClient.into.dir("client"))
        }
    }
}

val packClient = tasks.register<PackClient>("packClient") {
    from.set(layout.projectDirectory.dir("../../dist"))
    files.from(fileTree(layout.projectDirectory.dir("../../dist")))
}

// `-Px86`: a build for the emulator alone.
val emulator = providers.gradleProperty("x86").isPresent

// An ABI goes into an APK only with all of its libraries. With one missing, the
// others still put it there, and a device that prefers it would find no Host.
val libraries = listOf("libhost_android.so", "libstreamingapp_torrent.so", "libffmpegJNI.so")
fun missing(abi: String): List<String> = libraries.filterNot { library ->
    listOf(layout.projectDirectory.dir("src/main/jniLibs").asFile, ffmpeg.resolve("jniLibs"))
        .any { it.resolve("$abi/$library").isFile }
}

// `-Pabis=a,b` names them, and each must be complete. Unnamed, those that are go in.
val namedAbis = providers.gradleProperty("abis").orNull?.split(",")
val candidateAbis = namedAbis ?: (listOf("armeabi-v7a", "arm64-v8a") + if (emulator) listOf("x86") else emptyList())
val abis = candidateAbis.filter { missing(it).isEmpty() }
val refusedAbis = (candidateAbis - abis.toSet()).map { "$it lacks ${missing(it).joinToString()}" }

val checkAbis = tasks.register("checkAbis") {
    val refused = refusedAbis
    val none = abis.isEmpty()
    val named = namedAbis != null
    doLast {
        if (none || named && refused.isNotEmpty()) {
            throw GradleException("No APK: ${refused.joinToString("; ")}. Run scripts/android/build.sh.")
        }
        refused.forEach { logger.warn("Left out of the APK: $it.") }
    }
}
tasks.configureEach {
    if (name.startsWith("merge") && name.endsWith("JniLibFolders")) dependsOn(checkAbis)
}

android {
    namespace = "dev.streamingapp.tv"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.streamingapp.tv"
        minSdk = 25
        // What the throwaway on the stick ran with (#556).
        targetSdk = 34
        versionCode = providers.gradleProperty("versionCode").getOrElse("1").toInt()
        versionName = providers.gradleProperty("versionName").getOrElse("0.1.0")
        ndk {
            abiFilters += abis
        }
        // The emulator has no hardware decoder to refuse a Stream by.
        buildConfigField("boolean", "SOFTWARE_VIDEO", "$emulator")
    }

    buildFeatures.buildConfig = true

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "rules.pro")
            // So that a local release build installs. What is published is signed
            // again, with a key Gradle never sees (scripts/android/sign.sh).
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    // The Torrent engine is a program, and Android runs one only from a file:
    // the native libraries are extracted at install (ADR-0058 §5).
    packaging.jniLibs.useLegacyPackaging = true

    sourceSets.getByName("main") {
        java.directories.add(ffmpeg.resolve("java").path)
        jniLibs.directories.add(ffmpeg.resolve("jniLibs").path)
    }
}

androidComponents.onVariants { variant ->
    variant.sources.assets?.addGeneratedSourceDirectory(packLicenses, PackLicenses::into)
    variant.sources.assets?.addGeneratedSourceDirectory(packClient, PackClient::into)
}

dependencies {
    implementation("androidx.media3:media3-exoplayer:1.11.2")
    implementation("androidx.media3:media3-exoplayer-hls:1.11.2")
    implementation("androidx.media3:media3-ui:1.11.2")
    implementation("androidx.media3:media3-decoder:1.11.2")
    // The idle screen's QR code.
    implementation("com.google.zxing:core:3.5.3")
    // Annotations Media3's FFmpeg sources name; neither adds code to the APK.
    compileOnly("androidx.annotation:annotation:1.9.1")
    compileOnly("org.checkerframework:checker-qual:3.49.0")

    testImplementation("junit:junit:4.13.2")
    // android.jar's org.json does nothing on the JVM.
    testImplementation("org.json:json:20250517")
}
