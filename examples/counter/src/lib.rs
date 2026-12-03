//! The counter sample from docs/dsl.md §3.

use morpho_core::prelude::*;

#[component]
pub fn counter() -> impl View {
    let count = state(0);
    // The body reads only this, so it re-runs once, when the count reaches 10.
    let ten = derived(move || count.get() >= 10);

    vstack((
        // A deferred read: the text updates on each tap without the body.
        text(rx!("Taps: {count}")).font_size(32.0).bold(),
        button("Tap", move || count.update(|c| *c += 1)),
        ten.get().then(|| text("🎉 Ten!").font_size(24.0)),
    ))
    .spacing(24.0)
    .alignment(Align::Center)
    .arrangement(Arrangement::Center)
    .fill_max_size()
}

// The Android entry point. Desktop uses src/main.rs.
#[cfg(target_os = "android")]
morpho_android::main!(counter);
