//! Async on the UI thread: a `.task` clock, `compute` on another thread, and
//! a plain thread reporting progress through `StateSender`.
//!
//! ```text
//! cargo run -p morpho-desktop --example tasks
//! ```

use std::time::Duration;

use morpho_core::prelude::*;

const ACCENT: Color = Color::rgb(0x51, 0x2B, 0xD4);

/// Primes below `n`, slowly on purpose.
fn count_primes(n: u64) -> usize {
    (2..n)
        .filter(|&k| (2..k).take_while(|d| d * d <= k).all(|d| k % d != 0))
        .count()
}

#[component]
fn tasks() -> impl View {
    let seconds = state(0u32);
    let primes = state("Not counted yet".to_string());
    let progress = state(0u32);

    vstack((
        text("Tasks").font_size(24.0).bold(),
        // Runs while the text is shown; cancelled with it.
        text(rx!("Open for {seconds} s")).task(async move {
            loop {
                sleep(Duration::from_secs(1)).await;
                seconds.update(|s| *s += 1);
            }
        }),
        text(primes),
        button("Count primes below 2,000,000", move || {
            primes.set("Counting on another thread…".into());
            spawn(async move {
                let n = compute(|| count_primes(2_000_000)).await;
                primes.set(format!("{n} primes below 2,000,000"));
            });
        })
        .background(ACCENT)
        .corner_radius(8.0)
        .fill_max_width(),
        text(rx!("Import: {progress} %")),
        button("Run an import on a thread", move || {
            let tx = progress.sender();
            std::thread::spawn(move || {
                for p in 0..=100 {
                    tx.set(p);
                    std::thread::sleep(Duration::from_millis(30));
                }
            });
        })
        .background(ACCENT)
        .corner_radius(8.0)
        .fill_max_width(),
    ))
    .spacing(16.0)
    .padding(24.0)
    .fill_max_size()
}

fn main() {
    morpho_desktop::run(tasks);
}
