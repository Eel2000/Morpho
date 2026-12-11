use std::time::{Duration, Instant};

use morpho_core::prelude::*;
use morpho_io::{background as on_io_thread, background_stream, stream, tokio};

use crate::components::{heading, primary_button, progress_bar, screen, tonal_button};
use crate::routes::Page;
use crate::theme::{accent, muted};

/// How many ticks the stream sends.
const TICKS: u32 = 50;

/// Background work: a job awaited from the I/O thread, and a stream whose
/// items arrive on the UI thread one by one. Leaving the screen ends the
/// `.task`s, which aborts the work on the I/O thread.
#[component]
pub fn background() -> impl View {
    // Each tap on "Run" bumps `job`; `.task_id` starts the job again.
    let job = state(0u32);
    let result = state(String::from("Not run yet"));
    // The stream runs while `ticking`; each Start bumps `run`.
    let run = state(0u32);
    let ticking = state(false);
    let tick = state(0u32);

    let job_view =
        text(result.get())
            .font_size(14.0)
            .color(accent())
            .task_id(job.get(), async move {
                if job.get() == 0 {
                    return;
                }
                result.set("Working on the I/O thread…".into());
                let started = Instant::now();
                let thread = on_io_thread(async {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    std::thread::current().name().unwrap_or("?").to_string()
                })
                .await;
                // Back on the UI thread.
                result.set(format!(
                    "Done on \"{thread}\" in {:.1} s, shown on the UI thread",
                    started.elapsed().as_secs_f32()
                ));
            });

    let ticker = progress_bar(tick.get() as f32 * 100.0 / TICKS as f32).task_id(
        (run.get(), ticking.get()),
        async move {
            if !ticking.get() {
                return;
            }
            tick.set(0);
            let mut ticks = background_stream(stream(|tx| async move {
                for i in 1..=TICKS {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    if !tx.send(i).await {
                        return;
                    }
                }
            }));
            while let Some(i) = ticks.next().await {
                tick.set(i);
            }
            ticking.set(false);
        },
    );

    screen(
        Page::Background,
        vstack((
            vstack((
                heading("A job"),
                note("background(future) runs it on the I/O thread; .await resumes here."),
                primary_button("Run a 1.5 s job", move || job.update(|j| *j += 1))
                    .fill_max_width(),
                job_view,
            ))
            .spacing(8.0),
            vstack((
                heading("A stream"),
                note("background_stream(..) sends each item back as it comes. Stop, or leaving the screen, ends it on the I/O thread too."),
                ticker,
                text(format!("Tick {} of {TICKS}", tick.get()))
                    .font_size(14.0)
                    .color(muted()),
                hstack((
                    primary_button("Start", move || {
                        run.update(|r| *r += 1);
                        ticking.set(true);
                    })
                    .weight(1.0),
                    tonal_button("Stop", move || ticking.set(false)).weight(1.0),
                ))
                .spacing(8.0),
            ))
            .spacing(8.0),
        ))
        .spacing(20.0),
    )
}

fn note(label: &str) -> impl View {
    text(label).font_size(14.0).color(muted())
}
