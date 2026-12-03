//! `.task(async { .. })`: a future that runs while a view is in the tree
//! (docs/dsl.md §12).

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;

use super::{Cx, View};
use crate::runtime::{spawn_unowned, Task};
use crate::tree::NodeId;

/// A view with a task. See [`TaskExt::task`].
pub struct WithTask<V> {
    view: V,
    future: RefCell<Option<Pin<Box<dyn Future<Output = ()>>>>>,
}

/// `.task(..)` on any view.
pub trait TaskExt: View + Sized {
    /// Runs `future` on the UI executor from the frame this view appears in
    /// until it disappears, when the task is cancelled (SwiftUI's `.task`,
    /// Compose's `LaunchedEffect`):
    ///
    /// ```ignore
    /// text(rx!("{seconds} s")).task(async move {
    ///     loop {
    ///         sleep(Duration::from_secs(1)).await;
    ///         seconds.update(|s| *s += 1);
    ///     }
    /// })
    /// ```
    ///
    /// The future from the first build runs; when the body runs again the
    /// new one is dropped without being polled.
    fn task(self, future: impl Future<Output = ()> + 'static) -> WithTask<Self> {
        WithTask {
            view: self,
            future: RefCell::new(Some(Box::pin(future))),
        }
    }
}

impl<V: View> TaskExt for V {}

impl<V: View> View for WithTask<V> {
    type State = (V::State, Option<Task>);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (id, state) = self.view.build(cx);
        let task = self.future.borrow_mut().take().map(spawn_unowned);
        (id, (state, task))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.0, cx);
    }

    fn teardown(&self, state: Self::State, cx: &mut Cx) {
        if let Some(task) = state.1 {
            task.cancel();
        }
        self.view.teardown(state.0, cx);
    }

    fn node(state: &Self::State) -> NodeId {
        V::node(&state.0)
    }
}
