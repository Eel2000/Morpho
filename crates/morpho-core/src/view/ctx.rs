//! Values a view hands down to everything built inside it: the navigator of
//! the nearest `navigation_stack`, the bar a screen writes its title to.
//!
//! Apps reach it through `provide` / `use_ctx` (docs/app-basics.md §7). A
//! context is an immutable list, so passing it down is a pointer copy. It flows two ways:
//! - **while building:** [`crate::view::Cx::ctx`] is the context of the view
//!   being built. A view that provides a value builds its children with a
//!   longer list and restores the old one afterwards.
//! - **while a body runs:** a component keeps the context it was built in
//!   and makes it the *ambient* one while its body runs, at build and when
//!   it recomposes later, so `use_navigator()` in a body finds it. It also
//!   builds its children in it, so a component that recomposes on its own
//!   (outside its parent's build) still passes the right context down.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// An immutable list of values, newest first.
#[derive(Clone, Default)]
pub(crate) struct Ctx(Option<Rc<Link>>);

struct Link {
    value: Rc<dyn Any>,
    next: Ctx,
}

impl Ctx {
    /// This context with `value` in front, hiding an older value of its type.
    pub(crate) fn with<T: 'static>(&self, value: T) -> Ctx {
        self.with_any(Rc::new(value))
    }

    /// This context with an already boxed value in front.
    pub(crate) fn with_any(&self, value: Rc<dyn Any>) -> Ctx {
        Ctx(Some(Rc::new(Link {
            value,
            next: self.clone(),
        })))
    }

    /// The newest value of type `T`.
    pub(crate) fn get<T: Clone + 'static>(&self) -> Option<T> {
        let mut link = self.0.as_ref();
        while let Some(l) = link {
            if let Some(v) = l.value.downcast_ref::<T>() {
                return Some(v.clone());
            }
            link = l.next.0.as_ref();
        }
        None
    }
}

thread_local! {
    static AMBIENT: RefCell<Ctx> = RefCell::new(Ctx::default());
}

/// Runs `f` with `ctx` as the ambient context, restoring the old one after.
pub(crate) fn with_ambient<R>(ctx: &Ctx, f: impl FnOnce() -> R) -> R {
    let old = AMBIENT.with(|a| std::mem::replace(&mut *a.borrow_mut(), ctx.clone()));
    let out = f();
    AMBIENT.with(|a| *a.borrow_mut() = old);
    out
}

/// The newest ambient value of type `T`: one a view above the running body
/// provided.
pub(crate) fn ambient<T: Clone + 'static>() -> Option<T> {
    AMBIENT.with(|a| a.borrow().get::<T>())
}
