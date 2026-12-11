//! VoiceOver (docs/polish.md §11): `MorphoView` is an accessibility
//! container whose elements are the nodes the app reports
//! (`App::accessibility_nodes`). An element keeps its identity while its
//! node lives, so VoiceOver's focus stays put across frames; a double tap
//! runs the node's action in Rust. After a frame whose nodes changed, the
//! view posts a layout change, once VoiceOver has asked for elements.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use morpho_core::accessibility::{encode, AccessibilityNode, AccessibilityRole};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString};
use objc2_ui_kit::{
    UIAccessibilityElement, UIAccessibilityLayoutChangedNotification,
    UIAccessibilityPostNotification, UIAccessibilityTraitAdjustable, UIAccessibilityTraitButton,
    UIAccessibilityTraitHeader, UIAccessibilityTraitImage, UIAccessibilityTraitSelected,
    UIAccessibilityTraitStaticText, UIAccessibilityTraitUpdatesFrequently, UIAccessibilityTraits,
};

use crate::host;

pub struct ElementIvars {
    /// The node's id (`AccessibilityNode::id`).
    id: Cell<u64>,
}

define_class!(
    // SAFETY: UIAccessibilityElement has no subclassing requirements; no
    // Drop impl.
    #[unsafe(super(UIAccessibilityElement))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ElementIvars]
    pub struct MorphoElement;

    impl MorphoElement {
        /// VoiceOver's double tap.
        #[unsafe(method(accessibilityActivate))]
        fn activate(&self) -> bool {
            host::accessibility::activate(self.ivars().id.get())
        }
    }
);

#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{Cell, HashMap, MorphoElement, RefCell, Retained};
    thread_local! {
        /// The elements by node id, kept while their node lives.
        pub(super) static ELEMENTS: RefCell<HashMap<u64, Retained<MorphoElement>>> =
            RefCell::new(HashMap::new());
        /// VoiceOver (or another assistive tool) has asked for elements.
        pub(super) static ASKED: Cell<bool> = const { Cell::new(false) };
        /// The nodes last given, encoded.
        pub(super) static SENT: RefCell<String> = const { RefCell::new(String::new()) };
    }
}
use tls::{ASKED, ELEMENTS, SENT};

/// The view's elements now, reusing those whose node is still there.
pub(crate) fn elements(container: &AnyObject) -> Retained<NSArray<MorphoElement>> {
    ASKED.set(true);
    let Some(mtm) = MainThreadMarker::new() else {
        return NSArray::new();
    };
    let nodes = host::accessibility::nodes();
    SENT.set(encode(&nodes));
    ELEMENTS.with_borrow_mut(|cache| {
        let mut kept = HashMap::new();
        let mut list = Vec::with_capacity(nodes.len());
        for node in &nodes {
            let element = cache
                .remove(&node.id)
                .unwrap_or_else(|| MorphoElement::new(mtm, container, node.id));
            describe(&element, node);
            kept.insert(node.id, element.clone());
            list.push(element);
        }
        *cache = kept;
        NSArray::from_retained_slice(&list)
    })
}

/// After a frame: tells VoiceOver when the nodes changed.
pub(crate) fn flush() {
    if !ASKED.get() {
        return;
    }
    let now = encode(&host::accessibility::nodes());
    if SENT.with_borrow(|sent| *sent == now) {
        return;
    }
    SENT.set(now);
    // SAFETY: a layout change takes no argument (or the element to focus).
    unsafe { UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, None) };
}

impl MorphoElement {
    fn new(mtm: MainThreadMarker, container: &AnyObject, id: u64) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ElementIvars { id: Cell::new(id) });
        // SAFETY: `initWithAccessibilityContainer:` is the designated
        // initializer; the container is the view, which outlives it.
        unsafe { msg_send![super(this), initWithAccessibilityContainer: container] }
    }
}

/// Copies a node's label, value, hint, traits and frame to its element.
fn describe(element: &MorphoElement, node: &AccessibilityNode) {
    let text = |s: &str| (!s.is_empty()).then(|| NSString::from_str(s));
    element.setAccessibilityLabel(text(&node.label).as_deref());
    let value = match node.checked {
        Some(true) => "on".to_string(),
        Some(false) => "off".to_string(),
        None => node.value.clone(),
    };
    element.setAccessibilityValue(text(&value).as_deref());
    element.setAccessibilityHint(text(&node.hint).as_deref());
    element.setAccessibilityTraits(traits(node));
    let r = node.rect;
    element.setAccessibilityFrameInContainerSpace(CGRect::new(
        CGPoint::new(r.x as f64, r.y as f64),
        CGSize::new(r.width as f64, r.height as f64),
    ));
}

fn traits(node: &AccessibilityNode) -> UIAccessibilityTraits {
    // SAFETY: UIKit's trait constants, read on the main thread.
    unsafe {
        let mut t = match node.role {
            AccessibilityRole::Header => UIAccessibilityTraitHeader,
            AccessibilityRole::Image => UIAccessibilityTraitImage,
            AccessibilityRole::Slider => UIAccessibilityTraitAdjustable,
            AccessibilityRole::ProgressBar => UIAccessibilityTraitUpdatesFrequently,
            AccessibilityRole::Text => UIAccessibilityTraitStaticText,
            _ => 0,
        };
        if node.actionable && node.role != AccessibilityRole::TextField {
            t |= UIAccessibilityTraitButton;
        }
        if node.selected {
            t |= UIAccessibilityTraitSelected;
        }
        t
    }
}
