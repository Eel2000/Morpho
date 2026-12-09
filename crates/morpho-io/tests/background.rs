//! `background`, `background_stream` and `stream`: on a minimal executor,
//! then awaited by a `.task` in a Morpho `App`.

use std::future::Future;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::{Duration, Instant};

use morpho_core::prelude::*;
use morpho_core::text::FixedWidthText;
use morpho_core::DrawCmd;
use morpho_io::{background, background_stream, stream, tokio, THREAD_NAME};

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Polls `future` on this thread until it is ready.
fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

#[test]
fn background_runs_on_the_io_thread_and_returns_its_output() {
    let caller = std::thread::current().id();
    let (name, id) = block_on(background(async {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let me = std::thread::current();
        (me.name().map(String::from), me.id())
    }));
    assert_eq!(name.as_deref(), Some(THREAD_NAME));
    assert_ne!(id, caller);
}

#[test]
#[should_panic(expected = "boom")]
fn a_panic_on_the_io_thread_resumes_where_the_result_is_awaited() {
    block_on(background(async { panic!("boom") }));
}

#[test]
fn dropping_the_result_aborts_the_work() {
    let done = Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let work = background(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        flag.store(true, Ordering::SeqCst);
    });
    drop(work);
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !done.load(Ordering::SeqCst),
        "the work ran on after the drop"
    );
    // The I/O thread still serves the next caller.
    assert_eq!(block_on(background(async { 7 })), 7);
}

#[test]
fn a_background_stream_delivers_its_items_in_order() {
    let mut items = background_stream(stream(|tx| async move {
        for i in 1..=5 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            if !tx.send(i).await {
                return;
            }
        }
    }));
    let mut got = Vec::new();
    while let Some(i) = block_on(items.next()) {
        got.push(i);
    }
    assert_eq!(got, [1, 2, 3, 4, 5]);
}

#[test]
fn dropping_a_background_stream_stops_it() {
    let sent = Arc::new(AtomicUsize::new(0));
    let count = sent.clone();
    let mut items = background_stream(stream(move |tx| async move {
        loop {
            tokio::time::sleep(Duration::from_millis(5)).await;
            count.fetch_add(1, Ordering::SeqCst);
            if !tx.send(()).await {
                return;
            }
        }
    }));
    block_on(items.next());
    block_on(items.next());
    drop(items);
    std::thread::sleep(Duration::from_millis(50));
    let after_drop = sent.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(sent.load(Ordering::SeqCst), after_drop, "still producing");
}

fn texts(app: &mut App) -> Vec<String> {
    app.frame()
        .commands()
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Draws frames until `want` shows, for up to 5 s.
fn frames_until(app: &mut App, want: &str) {
    let start = Instant::now();
    while !texts(app).iter().any(|t| t == want) {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{want} never showed"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_task_awaits_background_work_and_sets_state_on_the_ui_thread() {
    let root = component(|| {
        let result = state(String::from("waiting"));
        text(result.get()).task(async move {
            let name = background(async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                std::thread::current().name().map(String::from)
            })
            .await;
            // Back on the UI thread: states can be set here.
            result.set(format!("from {}", name.unwrap_or_default()));
        })
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    assert_eq!(texts(&mut app), ["waiting"]);
    frames_until(&mut app, &format!("from {THREAD_NAME}"));
}

#[test]
fn a_task_reads_a_background_stream_item_by_item() {
    let root = component(|| {
        let total = state(0u32);
        text(format!("total {}", total.get())).task(async move {
            let mut items = background_stream(stream(|tx| async move {
                for i in 1..=4 {
                    if !tx.send(i).await {
                        return;
                    }
                }
            }));
            while let Some(i) = items.next().await {
                total.update(|t| *t += i);
            }
        })
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    frames_until(&mut app, "total 10");
}

#[test]
fn with_runtime_lends_the_io_runtime_to_setup_code() {
    assert!(tokio::runtime::Handle::try_current().is_err());
    let inside = morpho_io::with_runtime(|| tokio::runtime::Handle::try_current().is_ok());
    assert!(inside);
    assert!(tokio::runtime::Handle::try_current().is_err());
}
