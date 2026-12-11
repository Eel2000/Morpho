use std::time::Duration;

use morpho_core::prelude::*;

use crate::components::{primary_button, progress_bar, screen};
use crate::routes::Page;
use crate::theme::muted;

/// Async work: a `.task` that ticks while the screen is open, and a thread
/// that reports its progress through a `StateSender`.
#[component]
pub fn tasks() -> impl View {
    let seconds = state(0u32);
    let progress = state(0u32);
    let running = state(false);
    let start = move || {
        if running.get() {
            return;
        }
        running.set(true);
        progress.set(0);
        let (tx, done) = (progress.sender(), running.sender());
        std::thread::spawn(move || {
            for p in 1..=100 {
                std::thread::sleep(Duration::from_millis(25));
                tx.set(p);
            }
            done.set(false);
        });
    };
    let label = if running.get() {
        "Working…"
    } else {
        "Run a job on a thread"
    };

    screen(
        Page::Async,
        vstack((
            text(rx!("This screen has been open for {seconds} s"))
                .font_size(15.0)
                .task(async move {
                    loop {
                        sleep(Duration::from_secs(1)).await;
                        seconds.update(|s| *s += 1);
                    }
                }),
            progress_bar(progress.get() as f32),
            text(rx!("{progress} %")).font_size(14.0).color(muted()),
            primary_button(label, start).fill_max_width(),
        ))
        .spacing(8.0),
    )
}
