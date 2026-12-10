//! Menus and pickers placed next to their button (docs/app-basics.md §11).
//!
//! Their list is laid out at the window's top left on its layer; after
//! layout it is moved below the button (or above it when the window has no
//! room below), kept inside the window and its safe area.

use std::rc::Rc;

use super::App;
use crate::env::Look;
use crate::view::PopupCtl;

/// Space kept between a list and the window's edges.
const MARGIN: f32 = 8.0;

impl App {
    /// Moves each open list next to its button.
    pub(super) fn place_popups(&mut self) {
        self.cx.popups.retain(|p| p.strong_count() > 0);
        let mut ctls: Vec<Rc<PopupCtl>> = Vec::new();
        for ctl in self.cx.popups.iter().filter_map(|p| p.upgrade()) {
            if !ctls.iter().any(|c| Rc::ptr_eq(c, &ctl)) {
                ctls.push(ctl);
            }
        }
        for ctl in ctls {
            let (Some(anchor), Some(list)) = (ctl.anchor.get(), ctl.list.get()) else {
                continue;
            };
            let tree = &self.cx.tree;
            if !tree.contains(anchor) || !tree.contains(list) {
                continue;
            }
            let a = tree.frame(anchor);
            let size = tree.size(list);
            let at = tree.frame(list);
            let moved = tree.translation(list);
            // Where layout put it.
            let (ux, uy) = (at.x - moved.0, at.y - moved.1);
            let safe = self.safe_area;
            let bottom = safe.bottom.max(self.ime.keyboard);
            let (left, right) = (safe.left + MARGIN, self.size.width - safe.right - MARGIN);
            let (top, floor) = (safe.top + MARGIN, self.size.height - bottom - MARGIN);
            let look = ctl.look.get();
            // Material starts at the button's start; iOS takes the side of
            // the window the button is on.
            let end_aligned =
                look == Look::Cupertino && a.x + a.width / 2.0 > self.size.width / 2.0;
            let mut x = if end_aligned {
                a.x + a.width - size.width
            } else {
                a.x
            };
            if x + size.width > right {
                x = a.x + a.width - size.width;
            }
            let x = x.min(right - size.width).max(left);
            let gap = match look {
                Look::Material => 0.0,
                Look::Cupertino => 6.0,
            };
            let mut y = a.y + a.height + gap;
            if y + size.height > floor {
                let above = a.y - gap - size.height;
                y = if above >= top {
                    above
                } else {
                    (floor - size.height).max(top)
                };
            }
            let want = (x - ux, y - uy);
            if want != moved {
                self.cx.tree.set_translation(list, want);
            }
        }
    }
}
