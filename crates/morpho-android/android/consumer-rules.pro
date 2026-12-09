# Rust finds these classes through JNI, which R8 cannot see.
-keep class dev.morpho.** { *; }
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }
