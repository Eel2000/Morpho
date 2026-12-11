//! The UI executor: futures that run on the UI thread between frames
//! (docs/dsl.md §12, docs/architecture.md §11), and the queue other threads
//! use to reach it (`StateSender`, task wake-ups).
//!
//! Futures are polled by [`crate::app::App::frame`]. A future woken from any
//! thread puts its task in the ready list and calls the host's wake hook,
//! which schedules a frame on the UI thread.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};

use super::with_inner;

pub(crate) type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;
type Hook = Arc<dyn Fn() + Send + Sync>;

/// Work queued for the UI thread from anywhere. One per UI thread.
#[derive(Default)]
pub(crate) struct Shared {
    /// Tasks woken since the last poll: (index, generation).
    ready: Mutex<Vec<(usize, u32)>>,
    /// Closures to run on the UI thread (values sent to states).
    sent: Mutex<Vec<Sent>>,
    /// Asks the host to run a frame on the UI thread; callable from any
    /// thread. Unset in tests, which call `frame` themselves.
    wake: Mutex<Option<Hook>>,
}

pub(crate) struct Sent {
    /// For `StateSender::set`: the state, so a newer value replaces an older
    /// one still waiting.
    pub(crate) key: Option<(usize, u32)>,
    pub(crate) apply: Box<dyn FnOnce() + Send>,
}

impl Shared {
    pub(crate) fn wake(&self) {
        let hook = self.wake.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(hook) = hook {
            hook();
        }
    }

    pub(crate) fn send(&self, sent: Sent) {
        {
            let mut queue = self.sent.lock().unwrap_or_else(|e| e.into_inner());
            // Latest value per state: replace a waiting `set` of the same
            // state when nothing for it came after.
            let last_same = sent
                .key
                .and_then(|key| queue.iter().rposition(|s| s.key == Some(key)));
            match last_same {
                Some(i) if i == queue.len() - 1 => queue[i] = sent,
                _ => queue.push(sent),
            }
        }
        self.wake();
    }

    fn take_sent(&self) -> Vec<Sent> {
        std::mem::take(&mut *self.sent.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn take_ready(&self) -> Vec<(usize, u32)> {
        std::mem::take(&mut *self.ready.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Wakes one task: marks it ready and asks the host for a frame.
struct TaskWaker {
    task: (usize, u32),
    shared: Arc<Shared>,
}

impl Wake for TaskWaker {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        {
            let mut ready = self.shared.ready.lock().unwrap_or_else(|e| e.into_inner());
            if !ready.contains(&self.task) {
                ready.push(self.task);
            }
        }
        self.shared.wake();
    }
}

pub(crate) struct TaskSlot {
    generation: u32,
    /// `None` while the future is being polled, or once it finished or was
    /// cancelled.
    future: Option<LocalFuture>,
    live: bool,
}

/// A handle to a task on the UI executor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task {
    index: usize,
    generation: u32,
}

impl Task {
    /// Stops the task: its future is dropped and never polled again.
    pub fn cancel(self) {
        let future = with_inner(|rt| rt.cancel_task(self.index, self.generation));
        drop(future); // outside the borrow: it may hold scopes or state
    }

    /// Cancels inside a runtime borrow; the caller drops the future after.
    pub(crate) fn cancel_in(self, rt: &mut super::Inner) -> Option<LocalFuture> {
        rt.cancel_task(self.index, self.generation)
    }

    /// True once the future completed or the task was cancelled.
    pub fn is_finished(self) -> bool {
        with_inner(|rt| {
            rt.tasks
                .get(self.index)
                .is_none_or(|t| t.generation != self.generation || !t.live)
        })
    }
}

impl super::Inner {
    pub(crate) fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    fn insert_task(&mut self, future: LocalFuture) -> Task {
        let index = match self.free_tasks.pop() {
            Some(i) => i,
            None => {
                self.tasks.push(TaskSlot {
                    generation: 0,
                    future: None,
                    live: false,
                });
                self.tasks.len() - 1
            }
        };
        let slot = &mut self.tasks[index];
        slot.future = Some(future);
        slot.live = true;
        Task {
            index,
            generation: slot.generation,
        }
    }

    /// Ends a task. Returns its future, to drop outside the borrow.
    #[must_use]
    pub(crate) fn cancel_task(&mut self, index: usize, generation: u32) -> Option<LocalFuture> {
        let slot = self.tasks.get_mut(index)?;
        if slot.generation != generation || !slot.live {
            return None;
        }
        slot.live = false;
        slot.generation = slot.generation.wrapping_add(1);
        self.free_tasks.push(index);
        slot.future.take()
    }
}

/// Runs `future` on the UI executor. It may hold `State` handles and set
/// them.
///
/// Called while a component body runs, the task belongs to that component
/// and is cancelled when the component leaves the tree. Called elsewhere (a
/// tap handler), it runs until it finishes or is cancelled through the
/// returned [`Task`].
///
/// It is first polled in the next frame (`App::frame`), then whenever it is
/// woken.
pub fn spawn(future: impl Future<Output = ()> + 'static) -> Task {
    let task = spawn_unowned(future);
    with_inner(|rt| {
        if let Some(&scope) = rt.current.last() {
            let entry = &mut rt.scopes[scope];
            match entry.groups.active() {
                Some(group) => group.tasks.push(task),
                None => entry.tasks.push(task),
            }
        }
    });
    task
}

/// [`spawn`] without an owner: the caller cancels it.
pub(crate) fn spawn_unowned(future: impl Future<Output = ()> + 'static) -> Task {
    let (task, shared) = with_inner(|rt| (rt.insert_task(Box::pin(future)), rt.shared()));
    shared
        .ready
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((task.index, task.generation));
    // Spawned on the UI thread: a frame request is enough to get it polled.
    super::request_frame();
    task
}

/// Applies values sent from other threads, in the order sent. Returns how
/// many.
pub(crate) fn apply_sent() -> usize {
    let shared = with_inner(|rt| rt.shared());
    let sent = shared.take_sent();
    let n = sent.len();
    for s in sent {
        (s.apply)();
    }
    n
}

/// Polls every task that is ready, once. Returns how many were polled.
pub(crate) fn run_ready() -> usize {
    let shared = with_inner(|rt| rt.shared());
    let mut polled = 0;
    for (index, generation) in shared.take_ready() {
        // Take the future out, so it can spawn or cancel tasks while polled.
        let future = with_inner(|rt| {
            let slot = rt.tasks.get_mut(index)?;
            (slot.generation == generation && slot.live)
                .then(|| slot.future.take())
                .flatten()
        });
        let Some(mut future) = future else { continue };
        let waker = Waker::from(Arc::new(TaskWaker {
            task: (index, generation),
            shared: shared.clone(),
        }));
        let done = future
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_ready();
        polled += 1;
        let leftover = with_inner(|rt| {
            let slot = &mut rt.tasks[index];
            let still_ours = slot.generation == generation && slot.live;
            if still_ours && !done {
                slot.future = Some(future);
                None
            } else {
                if still_ours {
                    // Finished: free the slot.
                    let _ = rt.cancel_task(index, generation);
                }
                Some(future)
            }
        });
        drop(leftover);
    }
    polled
}

/// True if values were sent or live tasks woke since the last frame (a
/// cancelled task's waker may still be called; that wakes nothing).
pub(crate) fn has_work() -> bool {
    with_inner(|rt| {
        let shared = rt.shared();
        if !shared
            .sent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
        {
            return true;
        }
        let ready = shared.ready.lock().unwrap_or_else(|e| e.into_inner());
        ready.iter().any(|&(index, generation)| {
            rt.tasks
                .get(index)
                .is_some_and(|t| t.generation == generation && t.live)
        })
    })
}

/// The host's way to get a frame scheduled on the UI thread from any thread
/// (Android: a looper wake-up; desktop: an event-loop proxy). Call it on the
/// UI thread; it applies to that thread's runtime.
pub fn set_wake_hook(hook: impl Fn() + Send + Sync + 'static) {
    let shared = with_inner(|rt| rt.shared());
    *shared.wake.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(hook));
}

/// A future that resolves after `duration`. Each call sleeps on its own
/// thread for now (a timer wheel comes with the I/O runtime).
pub fn sleep(duration: std::time::Duration) -> impl Future<Output = ()> {
    compute(move || std::thread::sleep(duration))
}

/// Runs `f` on another thread and resolves on the UI thread with its
/// result. `f` must be `Send`; the result too. Each call uses its own
/// thread for now (a worker pool comes later).
pub fn compute<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Compute<T> {
    let cell: Arc<Mutex<ComputeCell<T>>> = Arc::new(Mutex::new(ComputeCell {
        value: None,
        waker: None,
    }));
    let out = cell.clone();
    std::thread::spawn(move || {
        let value = f();
        let waker = {
            let mut c = out.lock().unwrap_or_else(|e| e.into_inner());
            c.value = Some(value);
            c.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    });
    Compute { cell }
}

struct ComputeCell<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// The result of [`compute`], as a future.
pub struct Compute<T> {
    cell: Arc<Mutex<ComputeCell<T>>>,
}

impl<T> std::fmt::Debug for Compute<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compute").finish_non_exhaustive()
    }
}

impl<T> Future for Compute<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut c = self.cell.lock().unwrap_or_else(|e| e.into_inner());
        match c.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                c.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}
