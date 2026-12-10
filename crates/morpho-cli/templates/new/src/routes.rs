//! The screens the navigation stack can push.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The details of item `n`.
    Details(u32),
}
