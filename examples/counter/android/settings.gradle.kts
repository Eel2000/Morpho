import groovy.json.JsonSlurper

pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "counter"

// The Kotlin half of the Morpho host ships inside the morpho-android crate.
// Ask Cargo where that crate is, so the same build works whether it comes from
// this workspace, a git checkout or crates.io (docs/hosts.md §12).
val cargo: String = System.getenv("CARGO")
    ?: File(System.getProperty("user.home"), ".cargo/bin/cargo" + if (File.separatorChar == '\\') ".exe" else "")
        .takeIf { it.exists() }?.path
    ?: "cargo"

val metadata = providers.exec {
    workingDir = file("..") // the counter crate
    commandLine(cargo, "metadata", "--format-version", "1", "--filter-platform", "aarch64-linux-android")
}.standardOutput.asText.get()

@Suppress("UNCHECKED_CAST")
val packages = (JsonSlurper().parseText(metadata) as Map<String, Any>)["packages"] as List<Map<String, Any>>
val morphoAndroid = packages.firstOrNull { it["name"] == "morpho-android" }
    ?: error("morpho-android is not a dependency of this crate (cargo metadata)")

include(":morpho")
project(":morpho").projectDir = File(morphoAndroid["manifest_path"] as String).resolveSibling("android")

include(":app")
