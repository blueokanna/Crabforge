plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

val minimumAndroidApi = 24
val supportedAbis = mapOf("android-arm64" to "arm64-v8a", "android-x64" to "x86_64")
val targetPlatforms = providers.gradleProperty("target-platform").orNull
    ?.split(',')?.toSet() ?: supportedAbis.keys
val rustAbis = supportedAbis.filterKeys { it in targetPlatforms }.values
require(rustAbis.isNotEmpty()) { "Crabforge supports --target-platform=android-arm64,android-x64" }
// Keep a previous universal build out of a single-ABI APK, and vice versa.
val rustLibraries = layout.buildDirectory.dir("generated/crabforge/${rustAbis.joinToString("-")}/jniLibs")
val signingStore = providers.environmentVariable("CRABFORGE_ANDROID_KEYSTORE")
val rustlsAndroidVersion = providers.fileContents(rootProject.layout.projectDirectory.file("../../Cargo.lock"))
    .asText.map { lock ->
        Regex("""(?m)^name = "rustls-platform-verifier-android"\r?\nversion = "([^"]+)"$""")
            .find(lock)?.groupValues?.get(1) ?: error("Missing Android TLS verifier in Cargo.lock")
    }

dependencies {
    implementation(rustlsAndroidVersion.map { "org.rustls:rustls-platform-verifier:$it" })
}

android {
    namespace = "io.github.blueokanna.crabforge"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = "28.2.13676358"

    // cargo-ndk copies every cdylib it sees. if-watch is already linked into
    // the bridge as a Rust library and also emits a hashed standalone cdylib.
    packaging.jniLibs.excludes.add("**/libif_watch-*.so")

    if (splits.abi.isEnable) {
        splits.abi {
            reset()
            include(*rustAbis.toTypedArray())
        }
    } else {
        // Flutter's default ABI list also includes ARMv7, which lacks a Rust bridge.
        defaultConfig.ndk.abiFilters.apply {
            clear()
            addAll(rustAbis)
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "io.github.blueokanna.crabforge"
        minSdk = minimumAndroidApi
        targetSdk = flutter.targetSdkVersion
        // Uses the version code from pubspec.yaml. When using split APKs, 1000 * ABI_VERSION
        // is added automatically by Flutter. (https://developer.android.com/studio/build/configure-apk-splits#configure-APK-versions)
        // You can force using the value of versionCode by specifying the `-P force-version-code-ignoring-abi=true`
        // flag during build.
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    if (signingStore.isPresent) {
        val publisher = signingConfigs.create("publisher") {
            storeFile = file(signingStore.get())
            storePassword = providers.environmentVariable("CRABFORGE_ANDROID_STORE_PASSWORD").get()
            keyAlias = providers.environmentVariable("CRABFORGE_ANDROID_KEY_ALIAS").get()
            keyPassword = providers.environmentVariable("CRABFORGE_ANDROID_KEY_PASSWORD").get()
        }
        buildTypes.getByName("release").signingConfig = publisher
    }
    buildTypes.getByName("release").proguardFiles("proguard-rules.pro")
}

androidComponents {
    val buildRustBridge = tasks.register<Exec>("buildRustBridge") {
        workingDir = rootProject.projectDir.resolve("../..")
        outputs.dir(rustLibraries)
        // Cargo tracks the Rust sources, generated inputs, and target dependencies.
        outputs.upToDateWhen { false }
        doFirst {
            environment("ANDROID_NDK_HOME", sdkComponents.ndkDirectory.get().asFile.absolutePath)
            environment("CARGO_TARGET_DIR", layout.buildDirectory.dir("cargo").get().asFile.absolutePath)
        }
        commandLine("cargo", "ndk", "--platform", minimumAndroidApi.toString())
        rustAbis.forEach { args("-t", it) }
        args(
            "-o", rustLibraries.get().asFile.absolutePath, "build", "--locked", "--release",
            "--package", "crabforge-bridge"
        )
    }
    onVariants { variant ->
        variant.sources.jniLibs?.addStaticSourceDirectory(rustLibraries.get().asFile.absolutePath)
    }
    tasks.named("preBuild").configure { dependsOn(buildRustBridge) }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

flutter {
    source = "../.."
}
