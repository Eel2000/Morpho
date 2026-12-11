//! Presented layers on the window: their place above the root view, their
//! transitions, scrims, input and back (docs/app-basics.md §2).

use super::App;
use crate::layer::{LayerId, Transition};
use crate::layout::{Insets, Modifier};
use crate::tree::NodeId;
use crate::{runtime, Color, DisplayList, DrawCmd, Rect};

/// What back closes.
enum Back {
    Stack(std::rc::Rc<dyn crate::view::NavHost>),
    Layer(LayerId),
    /// A modal layer that ignores back (an alert with no `Cancel`, a sheet
    /// with `interactive_dismiss(false)`): back does nothing, and must not
    /// reach the system, which would leave the app.
    Blocked,
}

impl App {
    /// Starts new layers' enter transitions, turns hidden ones around and
    /// removes those whose exit transition ended. Before layout.
    pub(super) fn step_layers(&mut self) {
        let now = (self.clock)();
        let mut gone = Vec::new();
        let mut moving = false;
        for layer in &mut self.cx.layers {
            let t = layer
                .transition
                .get_or_insert_with(|| Transition::new(0.0, 1.0, now, layer.style.enter));
            if layer.leaving && t.target() != 0.0 {
                t.retarget(now, 0.0, layer.style.exit);
            }
            if layer.leaving && t.done(now) {
                gone.push(layer.id);
            } else if !t.done(now) {
                moving = true;
            }
        }
        for id in gone {
            self.cx.remove_layer(id);
        }
        if moving {
            runtime::request_frame();
        }
    }

    /// Makes the window's children the root view's container, then every
    /// layer bottom to top, each padded like the root view.
    pub(super) fn sync_layers(&mut self) {
        let mut children = vec![self.base];
        children.extend(self.cx.layers.iter().map(|l| l.container));
        if self.cx.tree.children(self.root) != children.as_slice() {
            self.cx.tree.set_children(self.root, &children);
        }
        let containers: Vec<_> = self
            .cx
            .layers
            .iter()
            .map(|l| (l.container, l.style.ignores_safe_area))
            .collect();
        for (container, ignores) in containers {
            self.fill_window(container, self.root_insets(ignores));
        }
    }

    /// Sets a window child's modifiers to fill the window inside `insets`,
    /// if they changed (a change relays it out).
    pub(super) fn fill_window(&mut self, node: NodeId, insets: Insets) {
        let mut modifiers = Vec::new();
        if insets != Insets::default() {
            modifiers.push(Modifier::Padding(insets));
        }
        modifiers.push(Modifier::MatchParentSize);
        if self.cx.tree.modifiers(node) != modifiers.as_slice() {
            self.cx.tree.set_modifiers(node, modifiers);
        }
    }

    /// Each layer's progress, 0 (hidden) to 1 (shown).
    fn progress(&self, layer: &crate::layer::LayerEntry) -> f32 {
        let now = (self.clock)();
        layer.transition.map_or(0.0, |t| t.value(now))
    }

    /// Moves each layer by its transition's offset. After layout, so
    /// offsets relative to the content's size use this frame's size.
    pub(super) fn place_layers(&mut self) {
        let moves: Vec<_> = self
            .cx
            .layers
            .iter()
            .map(|layer| {
                let hidden = 1.0 - self.progress(layer);
                let size = layer
                    .content(&self.cx)
                    .map(|c| self.cx.tree.size(c))
                    .unwrap_or_default();
                let h = layer.style.hidden;
                let offset = (
                    (h.offset_fraction.0 * size.width + h.offset.0) * hidden,
                    (h.offset_fraction.1 * size.height + h.offset.1) * hidden,
                );
                (layer.container, offset)
            })
            .collect();
        for (container, offset) in moves {
            self.cx.tree.set_translation(container, offset);
        }
    }

    /// The root view, then each layer over its scrim, scaled and faded by
    /// its transition.
    pub(super) fn paint_layers(&self, list: &mut DisplayList) {
        self.cx.tree.paint(self.base, list);
        for layer in &self.cx.layers {
            let p = self.progress(layer);
            if let Some(scrim) = layer.style.scrim {
                let alpha = (f32::from(scrim.a) * p).round() as u8;
                if alpha > 0 {
                    list.push(DrawCmd::FillRect {
                        rect: Rect::new(0.0, 0.0, self.size.width, self.size.height),
                        color: Color { a: alpha, ..scrim },
                    });
                }
            }
            let h = layer.style.hidden;
            let opacity = h.opacity + (1.0 - h.opacity) * p;
            let scale = h.scale + (1.0 - h.scale) * p;
            let effect = opacity < 1.0 || scale != 1.0;
            if effect {
                let pivot = layer
                    .content(&self.cx)
                    .map(|c| {
                        let f = self.cx.tree.frame(c);
                        (f.x + f.width / 2.0, f.y + f.height / 2.0)
                    })
                    .unwrap_or_default();
                list.push(DrawCmd::PushLayer {
                    opacity,
                    scale: (scale, scale),
                    rotation: 0.0,
                    offset: (0.0, 0.0),
                    pivot,
                });
            }
            self.cx.tree.paint(layer.container, list);
            if effect {
                list.push(DrawCmd::PopLayer);
            }
        }
    }

    /// Where input goes, topmost first: the layers that are not leaving,
    /// down to and including the first modal one, then the root view if no
    /// modal layer covers it.
    pub(super) fn input_roots(&self) -> Vec<(NodeId, Option<LayerId>)> {
        let mut roots = Vec::new();
        for layer in self.cx.layers.iter().rev().filter(|l| !l.leaving) {
            roots.push((layer.container, Some(layer.id)));
            if layer.style.modal {
                return roots;
            }
        }
        roots.push((self.base, None));
        roots
    }

    /// The deepest node under the point that `accept` takes, in the topmost
    /// root that has one.
    pub(super) fn hit(&self, x: f32, y: f32, accept: impl Fn(NodeId) -> bool) -> Option<NodeId> {
        self.input_roots()
            .into_iter()
            .find_map(|(root, _)| self.cx.tree.hit_test(root, x, y, &accept))
    }

    /// The scroll nodes under the point, innermost first, in the topmost
    /// root that has one. A modal layer stops the search.
    pub(super) fn scrolls_at(&self, x: f32, y: f32) -> Vec<NodeId> {
        for (root, _) in self.input_roots() {
            let found = self.cx.tree.scrolls_at(root, x, y);
            if !found.is_empty() {
                return found;
            }
        }
        Vec::new()
    }

    /// The window child (the root view's container or a layer's) that holds
    /// `node`.
    pub(super) fn root_of(&self, node: NodeId) -> NodeId {
        self.cx
            .layers
            .iter()
            .map(|l| l.container)
            .find(|&c| self.cx.tree.is_attached(node, c))
            .unwrap_or(self.base)
    }

    /// The topmost modal layer, if a tap at (x, y) is on its scrim: outside
    /// its content, and the layer dismisses on such taps.
    pub(super) fn scrim_at(&self, x: f32, y: f32) -> Option<LayerId> {
        let (_, Some(id)) = *self.input_roots().first()? else {
            return None;
        };
        let layer = self.cx.layers.iter().find(|l| l.id == id)?;
        if !layer.style.modal || !layer.style.dismiss_on_scrim_tap {
            return None;
        }
        let content = layer.content(&self.cx)?;
        (!self.cx.tree.frame(content).contains(x, y)).then_some(id)
    }

    /// Runs a layer's dismiss handler, if it is still there.
    pub(super) fn dismiss_layer(&mut self, id: LayerId) {
        if let Some(handler) = self.cx.layer_dismiss(id) {
            (handler.borrow_mut())();
        }
    }

    /// True while back would close something in the app: the edit menu or
    /// a layer that closes on back. Android hosts take the back gesture
    /// only then, so leaving the app keeps the system's animation
    /// (docs/app-basics.md §5).
    pub fn wants_back(&self) -> bool {
        self.ime.menu.open || self.back_target().is_some()
    }

    /// Closes the topmost thing back closes: the edit menu, else the
    /// topmost layer that closes on back. False if there was nothing, so
    /// the host lets the system handle back.
    pub fn back(&mut self) -> bool {
        if self.ime.menu.open {
            self.hide_menu();
            return true;
        }
        match self.back_target() {
            Some(Back::Stack(host)) => host.pop(),
            Some(Back::Layer(id)) => self.dismiss_layer(id),
            Some(Back::Blocked) => return true,
            None => return false,
        }
        self.repaint();
        true
    }

    /// What back closes, topmost first: in each layer (then the root view),
    /// a navigation stack with a screen to pop, else the layer itself if it
    /// closes on back. A modal layer that does not takes back and does
    /// nothing with it: below it nothing is in reach.
    fn back_target(&self) -> Option<Back> {
        for (root, layer) in self.input_roots() {
            if let Some(host) = self.back_stack(root) {
                return Some(Back::Stack(host));
            }
            let Some(id) = layer else {
                continue;
            };
            let layer = self.cx.layers.iter().find(|l| l.id == id)?;
            if layer.style.dismiss_on_back {
                return Some(Back::Layer(id));
            }
            if layer.style.modal {
                return Some(Back::Blocked);
            }
        }
        None
    }

    /// True while a layer is moving.
    pub(super) fn layers_moving(&self) -> bool {
        let now = (self.clock)();
        self.cx
            .layers
            .iter()
            .any(|l| l.transition.is_none_or(|t| !t.done(now)) || l.leaving)
    }
}
