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
    }
}
