//! Morpho's I/O thread (docs/app-basics.md §9.1, docs/architecture.md §11).
//!
//! One thread runs a single-threaded Tokio runtime, started the first time
//! it is needed. [`background`] runs a future there and hands back a future
//! for the UI executor: `let user = background(fetch(id)).await;` inside a
//! `.task` or `spawn` resumes on the UI thread, where it can set `State`s.
//! [`background_stream`] does the same for each item of a stream.
//!
//! Dropping what they return aborts the work on the I/O thread, so a
//! `.task` that ends with its screen stops its requests too.
//!
//! `morpho-http` and `morpho-sqlite` build on this crate. Tokio is
//! re-exported for code that runs on the I/O thread
//! (`morpho_io::tokio::time::sleep`).

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};

pub use futures_core::Stream;
pub use tokio;

use tokio::runtime::{Builder, Handle};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// The name of the I/O thread, as `std::thread::current().name()` reports
/// it there.
pub const THREAD_NAME: &str = "morpho-io";

/// The I/O runtime, started on first use.
fn runtime() -> &'static Handle {
    static HANDLE: OnceLock<Handle> = OnceLock::new();
    HANDLE.get_or_init(|| {
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("morpho-io: cannot start the Tokio runtime");
        let handle = runtime.handle().clone();
        std::thread::Builder::new()
            .name(THREAD_NAME.into())
            .spawn(move || runtime.block_on(std::future::pending::<()>()))
            .expect("morpho-io: cannot start the I/O thread");
        handle
    })
}

/// Runs `f` on the calling thread with the I/O runtime as Tokio's current
/// one, for setup that looks it up but does not await: building a
/// `reqwest::Client` on the UI thread, for one.
pub fn with_runtime<R>(f: impl FnOnce() -> R) -> R {
    let _entered = runtime().enter();
    f()
}

/// Runs `future` on the I/O thread. Await the result on the UI thread
/// (in a `.task` or `spawn`); it resumes there with the output.
///
/// `future` and its output must be `Send`: they cross threads. A panic in
/// `future` resumes on the UI thread when the result is awaited. Dropping
/// the result aborts `future` at its next `.await`.
pub fn background<F>(future: F) -> Background<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    Background {
        task: runtime().spawn(future),
    }
}

/// The result of [`background`], as a future for the UI thread.
#[must_use = "the work is aborted when this is dropped; await it"]
#[derive(Debug)]
pub struct Background<T> {
    task: JoinHandle<T>,
}

impl<T> Background<T> {
    /// Whether the work on the I/O thread has ended.
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
}

impl<T> Future for Background<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        match Pin::new(&mut self.get_mut().task).poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(value)) => Poll::Ready(value),
            Poll::Ready(Err(e)) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
            // Only `abort` cancels the task, and only `Drop` calls it.
            Poll::Ready(Err(e)) => panic!("morpho-io: background task ended: {e}"),
        }
    }
}

impl<T> Drop for Background<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// How many items of a [`background_stream`] may wait for the UI thread
/// before the I/O thread pauses the stream.
const STREAM_BUFFER: usize = 64;

/// Runs `stream` on the I/O thread and delivers its items on the UI thread:
/// `while let Some(item) = updates.next().await { .. }` in a `.task`.
///
/// The I/O thread runs ahead by up to 64 items, then waits for the UI to
/// take them. Dropping the result stops the stream.
pub fn background_stream<S>(stream: S) -> BackgroundStream<S::Item>
where
    S: Stream + Send + 'static,
    S::Item: Send + 'static,
{
    let (tx, rx) = mpsc::channel(STREAM_BUFFER);
    let task = runtime().spawn(async move {
        let mut stream = Box::pin(stream);
        while let Some(item) = std::future::poll_fn(|cx| stream.as_mut().poll_next(cx)).await {
            if tx.send(item).await.is_err() {
                break; // the UI side is gone
            }
        }
    });
    BackgroundStream { rx, task }
}

/// The items of a [`background_stream`], on the UI thread.
#[must_use = "the stream is stopped when this is dropped"]
#[derive(Debug)]
pub struct BackgroundStream<T> {
    rx: mpsc::Receiver<T>,
    task: JoinHandle<()>,
}

impl<T> BackgroundStream<T> {
    /// The next item, or `None` once the stream has ended.
    pub async fn next(&mut self) -> Option<T> {
        self.rx.recv().await
    }
}

impl<T> Stream for BackgroundStream<T> {
    type Item = T;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        self.get_mut().rx.poll_recv(cx)
    }
}

impl<T> Drop for BackgroundStream<T> {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// A stream written as a function: `produce` gets a [`Sender`] and sends
/// items until it returns. Handy with [`background_stream`]:
///
/// ```ignore
/// let ticks = background_stream(stream(|tx| async move {
///     for i in 1..=10 {
///         tokio::time::sleep(Duration::from_millis(300)).await;
///         if !tx.send(i).await { break } // nobody listens any more
///     }
/// }));
/// ```
pub fn stream<T, F, Fut>(produce: F) -> impl Stream<Item = T>
where
    F: FnOnce(Sender<T>) -> Fut,
    Fut: Future<Output = ()>,
{
    // One slot: the producer waits until the item it sent is taken.
    let (tx, rx) = mpsc::channel(1);
    Produced {
        producer: Some(Box::pin(produce(Sender(tx)))),
        rx,
    }
}

/// Sends the items of a [`stream`].
#[derive(Debug)]
pub struct Sender<T>(mpsc::Sender<T>);

impl<T> Sender<T> {
    /// Sends `item`, waiting while the previous one has not been taken.
    /// `false` once nobody reads the stream: stop producing then.
    pub async fn send(&self, item: T) -> bool {
        self.0.send(item).await.is_ok()
    }
}

struct Produced<T, Fut> {
    producer: Option<Pin<Box<Fut>>>,
    rx: mpsc::Receiver<T>,
}

impl<T, Fut: Future<Output = ()>> Stream for Produced<T, Fut> {
    type Item = T;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<T>> {
        let this = self.get_mut();
        // Run the producer until it sends, waits or ends; its sender then
        // goes, and `poll_recv` sees the end once the items are taken.
        if let Some(producer) = this.producer.as_mut() {
            if producer.as_mut().poll(cx).is_ready() {
                this.producer = None;
            }
        }
        this.rx.poll_recv(cx)
    }
}
