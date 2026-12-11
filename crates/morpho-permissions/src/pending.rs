//! A value the platform hands over later, from any thread, as a future.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// The receiving end: a future of the value.
pub struct Pending<T> {
    slot: Arc<Mutex<Slot<T>>>,
}

/// The sending end. The first [`Answer::send`] counts; the rest are
/// ignored (a platform callback that fires twice).
pub struct Answer<T> {
    slot: Arc<Mutex<Slot<T>>>,
}

impl<T> std::fmt::Debug for Pending<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pending").finish_non_exhaustive()
    }
}

impl<T> std::fmt::Debug for Answer<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Answer").finish_non_exhaustive()
    }
}

impl<T> Clone for Answer<T> {
    fn clone(&self) -> Self {
        Answer {
            slot: self.slot.clone(),
        }
    }
}

/// A new pair.
pub fn pending<T>() -> (Answer<T>, Pending<T>) {
    let slot = Arc::new(Mutex::new(Slot {
        value: None,
        waker: None,
    }));
    (Answer { slot: slot.clone() }, Pending { slot })
}

/// A future that is ready at once.
pub fn ready<T>(value: T) -> Pending<T> {
    let (answer, pending) = pending();
    answer.send(value);
    pending
}

impl<T> Answer<T> {
    /// Hands the value over and wakes the task awaiting it.
    pub fn send(&self, value: T) {
        let waker = {
            let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
            if slot.value.is_some() {
                return;
            }
            slot.value = Some(value);
            slot.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Future for Pending<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        match slot.value.take() {
            Some(value) => Poll::Ready(value),
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::Wake;

    struct Count(AtomicUsize);
    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn the_value_wakes_the_task_once_and_later_answers_are_ignored() {
        let count = Arc::new(Count(AtomicUsize::new(0)));
        let waker = Waker::from(count.clone());
        let mut cx = Context::from_waker(&waker);
        let (answer, mut pending) = pending::<i32>();
        assert!(Pin::new(&mut pending).poll(&mut cx).is_pending());
        let other = answer.clone();
        std::thread::spawn(move || other.send(7)).join().unwrap();
        answer.send(8);
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
        assert_eq!(Pin::new(&mut pending).poll(&mut cx), Poll::Ready(7));
    }

    #[test]
    fn ready_is_ready() {
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        assert_eq!(Pin::new(&mut ready(3)).poll(&mut cx), Poll::Ready(3));
    }
}
