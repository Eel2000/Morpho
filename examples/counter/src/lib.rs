//! The counter sample from docs/dsl.md §3.

use morpho_core::prelude::*;

#[component]
pub fn counter() -> impl View {
    let count = state(0);

    vstack((
        text(format!("Taps: {}", count.get()))
            .font_size(32.0)
            .bold(),
        button("Tap", move || count.update(|c| *c += 1)),
        (count.get() >= 10).then(|| text("🎉 Ten!").font_size(24.0)),
    ))
    .spacing(24.0)
    .alignment(Align::Center)
    .arrangement(Arrangement::Center)
    .fill_max_size()
}

// The Android entry point. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(counter);
