//! Pull to refresh (docs/app-basics.md §6): a vertical scroll at its top,
//! dragged further down, pulls; released past a threshold it starts the
//! refresh, and its indicator shows until the refresh's future completes.
//!
//! Material: a disc with an arc slides down over the content. Cupertino:
//! the pull is the scroll's bounce (`overscroll.rs`): the content moves
//! down on the rubber band, uncovering the spokes above it, and the
//! threshold and resting place are measured on what shows, as with
//! `UIRefreshControl`.

use std::rc::Rc;

use super::App;
use crate::env::Look;
use crate::layer::{Curve, Timing, Transition};
use crate::runtime;
use crate::tree::{Content, NodeId};
use crate::view::{spinner_size, RefreshCtl, Spinner};

/// How far (points of pull, or of bounce on Cupertino) starts a refresh.
const THRESHOLD: f32 = 64.0;
/// Material: points of pull per point the finger moves.
const RESISTANCE: f32 = 0.5;

/// Where the pull rests while a refresh runs.
fn rest(look: Look) -> f32 {
    match look {
        Look::Material => spinner_size(look) + 16.0,
        Look::Cupertino => 56.0,
    }
}

const SETTLE: Timing = Timing {
    duration: 0.3,
    curve: Curve::STANDARD,
};

impl App {
    /// The live refreshable scrolls whose node is still in the tree.
    fn refreshers(&self) -> Vec<Rc<RefreshCtl>> {
        self.cx
            .refreshers
            .iter()
            .filter_map(|r| r.upgrade())
            .filter(|r| r.refresh.borrow().is_some() && self.cx.tree.contains(r.scroll))
            .collect()
    }

    /// Scroll nodes that refresh when pulled: a downward drag takes them
    /// even when their content fits.
    pub(super) fn refreshable_scrolls(&self) -> Vec<NodeId> {
        self.refreshers().iter().map(|r| r.scroll).collect()
    }

    fn refresher(&self, scroll: NodeId) -> Option<Rc<RefreshCtl>> {
        self.refreshers().into_iter().find(|r| r.scroll == scroll)
    }

    /// The finger drags `node` by `delta` (positive moves the content up).
    /// At the top, a drag down pulls, and a drag back up undoes the pull
    /// before it scrolls. True if the pull took the movement. Material
    /// only: Cupertino's pull is the bounce.
    pub(super) fn refresh_drag(&mut self, node: NodeId, delta: f32) -> bool {
        let Some(ctl) = self.refresher(node) else {
            return false;
        };
        if ctl.look == Look::Cupertino {
            return false;
        }
        let pull = ctl.pull.get();
        if pull <= 0.0 && !(delta < 0.0 && self.cx.tree.scroll_offset(node) <= 0.0) {
            return false;
        }
        ctl.settle.set(None);
        let wanted = pull - delta * RESISTANCE;
        if wanted < 0.0 {
            // Back past the top: the rest scrolls.
            self.cx.tree.scroll_by(node, -wanted / RESISTANCE);
        }
        ctl.pull.set(wanted.max(0.0));
        self.apply_refresh(&ctl);
        self.repaint();
        true
    }

    /// The finger lifted from `node`. True if it was pulled: past the
    /// threshold the refresh starts and the indicator stays; else it goes
    /// back. Either way, no fling. Material only, as for `refresh_drag`.
    pub(super) fn refresh_release(&mut self, node: NodeId) -> bool {
        let Some(ctl) = self.refresher(node) else {
            return false;
        };
        if ctl.look == Look::Cupertino {
            return false;
        }
        let pull = ctl.pull.get();
        if pull <= 0.0 {
            return false;
        }
        let rest = rest(ctl.look);
        let to = if ctl.refreshing.get().is_some() {
            rest
        } else if pull >= THRESHOLD {
            self.start_refresh(&ctl);
            rest
        } else {
            0.0
        };
        self.settle_pull(&ctl, to);
        true
    }

    /// Where a bounce on `node` comes to rest, as what shows (below zero:
    /// past the top): the refresh's resting place while a Cupertino refresh
    /// runs, else the edge. `top` is the edge it is past, `shown` what
    /// shows now. On `release`, a Cupertino pull past the threshold starts
    /// the refresh.
    pub(super) fn refresh_rest(
        &mut self,
        node: NodeId,
        top: bool,
        shown: f32,
        release: bool,
    ) -> f32 {
        let Some(ctl) = self.refresher(node) else {
            return 0.0;
        };
        if ctl.look != Look::Cupertino || !top {
            return 0.0;
        }
        if release && ctl.refreshing.get().is_none() && -shown >= THRESHOLD {
            self.start_refresh(&ctl);
        }
        if ctl.refreshing.get().is_some() {
            -rest(ctl.look)
        } else {
            0.0
        }
    }

    fn start_refresh(&mut self, ctl: &RefreshCtl) {
        let Some(refresh) = ctl.refresh.borrow().clone() else {
            return;
        };
        ctl.refreshing.set(Some((self.clock)()));
        ctl.finished.set(false);
        let finished = ctl.finished.clone();
        let future = refresh();
        // Runs until it completes, wherever the list goes.
        runtime::spawn_unowned(async move {
            future.await;
            finished.set(true);
            runtime::request_frame();
        });
    }

    fn settle_pull(&mut self, ctl: &RefreshCtl, to: f32) {
        let now = (self.clock)();
        ctl.settle
            .set(Some(Transition::new(ctl.pull.get(), to, now, SETTLE)));
        self.repaint();
    }

    /// Ends finished refreshes, moves settling pulls, and places each
    /// indicator. True while one moves or spins.
    pub(super) fn step_refresh(&mut self) -> bool {
        self.cx.refreshers.retain(|r| r.strong_count() > 0);
        let now = (self.clock)();
        let mut moving = false;
        for ctl in self.refreshers() {
            if ctl.finished.take() {
                ctl.refreshing.set(None);
                if self.pointer.is_none() {
                    match ctl.look {
                        Look::Material => self.settle_pull(&ctl, 0.0),
                        Look::Cupertino => self.overscroll_settle(ctl.scroll),
                    }
                }
            }
            if ctl.look == Look::Cupertino {
                // The pull is what the bounce shows at the top.
                ctl.pull
                    .set((-self.cx.tree.overscroll(ctl.scroll)).max(0.0));
            }
            if let Some(settle) = ctl.settle.get() {
                ctl.pull.set(settle.value(now));
                if settle.done(now) {
                    ctl.settle.set(None);
                } else {
                    moving = true;
                }
            }
            moving |= ctl.refreshing.get().is_some();
            self.apply_refresh(&ctl);
        }
        moving
    }

    fn apply_refresh(&mut self, ctl: &RefreshCtl) {
        let now = (self.clock)();
        let pull = ctl.pull.get();
        let size = spinner_size(ctl.look);
        let refreshing = ctl.refreshing.get();
        let tree = &mut self.cx.tree;
        tree.set_hidden(ctl.indicator, pull <= 0.0 && refreshing.is_none());
        match ctl.look {
            Look::Material => {
                tree.set_translation(ctl.indicator, (0.0, (pull - size).max(0.0)));
                tree.set_opacity(ctl.indicator, (pull / size).min(1.0));
            }
            Look::Cupertino => {
                // In the gap the bounce leaves above the content.
                tree.set_translation(ctl.indicator, (0.0, ((pull - size) / 2.0).max(0.0)));
                tree.set_opacity(ctl.indicator, (pull / size).min(1.0));
            }
        }
        let spinner = Spinner {
            look: ctl.look,
            progress: (pull / THRESHOLD).min(1.0),
            phase: refreshing.map(|start| (now - start) as f32),
            framed: true,
        };
        if tree.content(ctl.indicator) != Some(&Content::Spinner(spinner.clone())) {
            tree.set_content(ctl.indicator, Some(Content::Spinner(spinner)));
        }
    }
}
