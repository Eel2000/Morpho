//! Turns the spinners `progress()` shows (docs/app-basics.md §11).

use super::App;
use crate::tree::Content;
use crate::view::{Spinner, SpinnerCtl};

impl App {
    /// Sets each spinner's phase to the time since it first showed. True
    /// while any is on screen, so frames keep coming.
    pub(super) fn step_spinners(&mut self) -> bool {
        self.cx.spinners.retain(|s| s.strong_count() > 0);
        let now = (self.clock)();
        let spinners: Vec<std::rc::Rc<SpinnerCtl>> = self
            .cx
            .spinners
            .iter()
            .filter_map(|s| s.upgrade())
            .collect();
        let mut turning = false;
        for ctl in spinners {
            if !self.cx.tree.contains(ctl.node) {
                continue;
            }
            let start = match ctl.start.get() {
                Some(start) => start,
                None => {
                    ctl.start.set(Some(now));
                    now
                }
            };
            let spinner = Spinner {
                look: ctl.look,
                progress: 1.0,
                phase: Some((now - start) as f32),
                framed: false,
            };
            self.cx
                .tree
                .set_content(ctl.node, Some(Content::Spinner(spinner)));
            turning = true;
        }
        turning
    }
}
