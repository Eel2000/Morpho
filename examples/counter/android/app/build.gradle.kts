import javax.inject.Inject

plugins {
    id("com.android.application")
}

android {
    namespace = "dev.morpho.counter"
    compileSdk = 36
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "dev.morpho.counter"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    buildTypes {
        release {
            // R8 drops the unused Kotlin stdlib from the host. Native methods
            // and the manifest's activity are kept by the default rules.
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
}

dependencies {
    implementation(project(":morpho"))
}

/**
 * Builds the app's Rust library with cargo-ndk into a directory that becomes a
 * jniLibs source of every variant. Cargo decides what is stale, so the task
 * always runs and Cargo keeps it fast.
 */
abstract class CargoNdkBuild : DefaultTask() {
    @get:Input abstract val cargo: Property<String>

    @get:Input abstract val abis: ListProperty<String>

    @get:Input abstract val ndkDir: Property<String>

    @get:Internal abstract val crateDir: DirectoryProperty

    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @get:Inject abstract val execOps: ExecOperations

    @TaskAction
    fun build() {
        val out = outputDir.get().asFile
        out.deleteRecursively()
        execOps.exec {
            workingDir = crateDir.get().asFile
            environment("ANDROID_NDK_HOME", ndkDir.get())
            val targets = abis.get().flatMap { listOf("-t", it) }
            // Release even for debug APKs: unoptimised Rust makes the CPU
            // renderer too slow to judge the app by.
            commandLine(
                listOf(cargo.get(), "ndk") + targets +
                    listOf("--platform", "26", "-o", out.path, "build", "--lib", "--release"),
            )
        }
    }
}

// ABIs to build: `-Pmorpho.abis=arm64-v8a,x86_64`, else the device Android
// Studio is deploying to, else the two that cover phones and emulators.
val rustAbis: List<String> =
    (
        providers.gradleProperty("morpho.abis").orNull
            ?: providers.gradleProperty("android.injected.build.abi").orNull
            ?: "arm64-v8a,x86_64"
    ).split(',').map { it.trim() }.filter { it.isNotEmpty() }

val cargoBuild =
    tasks.register<CargoNdkBuild>("cargoBuild") {
        cargo.set(
            System.getenv("CARGO")
                ?: File(System.getProperty("user.home"), ".cargo/bin/cargo" + if (File.separatorChar == '\\') ".exe" else "")
                    .takeIf { it.exists() }
                    ?.path
                ?: "cargo",
        )
        abis.set(rustAbis)
        ndkDir.set(androidComponents.sdkComponents.ndkDirectory.map { it.asFile.path })
        crateDir.set(rootProject.layout.projectDirectory.dir("..")) // the counter crate
        outputDir.set(layout.buildDirectory.dir("rustJniLibs"))
        outputs.upToDateWhen { false }
    }

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoBuild, CargoNdkBuild::outputDir)
    }
}
