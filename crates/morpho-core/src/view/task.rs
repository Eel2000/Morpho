//! `.task(async { .. })`: a future that runs while a view is in the tree
//! (docs/dsl.md §11).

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

impl<V: std::fmt::Debug> std::fmt::Debug for WithTask<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithTask")
            .field("view", &self.view)
            .finish_non_exhaustive()
    }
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

    /// Like [`task`](TaskExt::task), restarted when `id` changes: the
    /// running task is cancelled and the future from this pass starts
    /// (Compose's `LaunchedEffect(key)`, SwiftUI's `.task(id:)`):
    ///
    /// ```ignore
    /// text(results).task_id(query.get(), async move {
    ///     let found = compute(move || search(&q)).await;
    ///     results.set(found);
    /// })
    /// ```
    fn task_id<I: PartialEq + 'static>(
        self,
        id: I,
        future: impl Future<Output = ()> + 'static,
    ) -> WithTaskId<Self, I> {
        WithTaskId {
            view: self,
            id,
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

/// A view with a task that restarts when its id changes. See
/// [`TaskExt::task_id`].
pub struct WithTaskId<V, I> {
    view: V,
    id: I,
    future: RefCell<Option<Pin<Box<dyn Future<Output = ()>>>>>,
}

impl<V: std::fmt::Debug, I: std::fmt::Debug> std::fmt::Debug for WithTaskId<V, I> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithTaskId")
            .field("view", &self.view)
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

impl<V: View, I: PartialEq + 'static> View for WithTaskId<V, I> {
    type State = (V::State, Option<Task>);

    fn build(&self, cx: &mut Cx) -> (NodeId, Self::State) {
        let (id, state) = self.view.build(cx);
        let task = self.future.borrow_mut().take().map(spawn_unowned);
        (id, (state, task))
    }

    fn rebuild(&self, prev: &Self, state: &mut Self::State, cx: &mut Cx) {
        self.view.rebuild(&prev.view, &mut state.0, cx);
        if self.id != prev.id {
            if let Some(task) = state.1.take() {
                task.cancel();
            }
            state.1 = self.future.borrow_mut().take().map(spawn_unowned);
        }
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
