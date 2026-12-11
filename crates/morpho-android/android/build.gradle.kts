// The Morpho Android glue (package dev.morpho): a thin Kotlin host that hands
// the surface, touches and lifecycle to Rust. Shipped inside the morpho-android
// crate; apps include it as a Gradle module found through `cargo metadata`
// (docs/hosts.md §12). Plugin versions come from the app's root build.
plugins {
    id("com.android.library")
}

android {
    namespace = "dev.morpho"
    compileSdk = 36

    defaultConfig {
        minSdk = 26
        // R8 cannot see JNI calls: keep the classes Rust looks up by name.
        consumerProguardFiles("consumer-rules.pro")
    }
}

// The rustls platform verifier's Kotlin component, when the app's Rust code
// uses it. The app's settings script reads its version from `cargo tree` and
// adds rustls's Maven repository (examples/counter/android/settings.gradle.kts).
val rustlsVerifier =
    gradle.extensions.extraProperties.let {
        if (it.has("morpho.rustlsVerifier")) it.get("morpho.rustlsVerifier") as String? else null
    }
dependencies {
    if (rustlsVerifier != null) {
        implementation("org.rustls:rustls-platform-verifier:$rustlsVerifier")
    }
}
