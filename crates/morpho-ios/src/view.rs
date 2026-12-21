//! The UIKit classes, defined in Rust: `MorphoView` (a `UIView` on a
//! `CAMetalLayer`), `MorphoViewController` and the scene observer.

use crate::host;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, NSObject};
use objc2::{
    define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_core_foundation::CGRect;
use objc2_foundation::{
    NSArray, NSNotification, NSNotificationCenter, NSRunLoop, NSRunLoopCommonModes, NSSet,
};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange, CAMetalLayer};
use objc2_ui_kit::{
    UIColor, UIEvent, UISceneDidActivateNotification, UISceneDidEnterBackgroundNotification,
    UISceneWillDeactivateNotification, UISceneWillEnterForegroundNotification, UIStatusBarStyle,
    UITouch, UITouchPhase, UITraitCollection, UITraitEnvironment, UIUserInterfaceStyle, UIView,
    UIViewController,
};
use std::cell::{OnceCell, RefCell};

/// Touch phases passed to [`host::touch::update`].
pub mod phase {
    pub const DOWN: i32 = 0;
    pub const MOVE: i32 = 1;
    pub const UP: i32 = 2;
    pub const CANCEL: i32 = 3;
}

#[derive(Default)]
pub struct ViewIvars {
    /// The finger that drives taps and scrolling (one, like the Android host).
    touch: RefCell<Option<Retained<UITouch>>>,
    /// Runs frames; paused whenever the app has nothing new to show.
    link: OnceCell<Retained<CADisplayLink>>,
}

define_class!(
    // SAFETY: UIView has no subclassing requirements; no Drop impl.
    #[unsafe(super(UIView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewIvars]
    pub struct MorphoView;

    impl MorphoView {
        #[unsafe(method(layerClass))]
        fn layer_class() -> &'static AnyClass {
            CAMetalLayer::class()
        }

        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: UIView's own layoutSubviews, which takes and returns nothing.
            let _: () = unsafe { msg_send![super(self), layoutSubviews] };
            self.update_size();
        }

        #[unsafe(method(didMoveToWindow))]
        fn did_move_to_window(&self) {
            // SAFETY: UIView's own didMoveToWindow, which takes and returns nothing.
            let _: () = unsafe { msg_send![super(self), didMoveToWindow] };
            self.update_size();
        }

        #[unsafe(method(safeAreaInsetsDidChange))]
        fn safe_area_insets_did_change(&self) {
            // SAFETY: UIView's own safeAreaInsetsDidChange, which takes and
            // returns nothing.
            let _: () = unsafe { msg_send![super(self), safeAreaInsetsDidChange] };
            let i = self.safeAreaInsets();
            host::system::safe_area(i.left as f32, i.top as f32, i.right as f32, i.bottom as f32);
        }

        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) {
            if !host::frame::needs_frame() {
                link.setPaused(true);
                host::frame::sleep();
                return;
            }
            host::frame::render(&self.metal_layer());
            host::text_input::flush();
            crate::a11y::flush();
        }

        /// A container, not an element: VoiceOver reads its elements.
        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        /// What the app reports, one element per node, in reading order.
        #[unsafe(method(accessibilityElements))]
        /// Returned autoreleased (the getter's convention): `Retained` is not
        /// a return type `define_class!` accepts here.
        fn accessibility_elements(&self) -> *mut NSArray<crate::a11y::MorphoElement> {
            Retained::autorelease_return(crate::a11y::elements(self))
        }

        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            let mut active = self.ivars().touch.borrow_mut();
            if active
                .as_ref()
                .is_some_and(|t| matches!(t.phase(), UITouchPhase::Ended | UITouchPhase::Cancelled))
            {
                // UIKit never delivered its end: cancel it before a new one.
                let old = active.take().unwrap();
                self.send(phase::CANCEL, &old);
            }
            if active.is_some() {
                return;
            }
            if let Some(t) = touches.anyObject() {
                self.send(phase::DOWN, &t);
                *active = Some(t);
            }
        }

        #[unsafe(method(touchesMoved:withEvent:))]
        fn touches_moved(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            if let Some(t) = self.ivars().touch.borrow().as_ref() {
                if touches.containsObject(t) {
                    self.send(phase::MOVE, t);
                }
            }
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.end_touch(touches, phase::UP);
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            self.end_touch(touches, phase::CANCEL);
        }
    }
);

impl MorphoView {
    pub fn new(mtm: MainThreadMarker, frame: CGRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewIvars::default());
        // SAFETY: `initWithFrame:` is UIView's designated initializer.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.setMultipleTouchEnabled(false);
        view.setBackgroundColor(Some(&UIColor::whiteColor()));
        host::frame::configure_layer(&view.metal_layer());

        // SAFETY: `tick:` takes the display link; the run loop keeps it, and
        // it keeps the view (which lives as long as the app).
        let link = unsafe { CADisplayLink::displayLinkWithTarget_selector(&view, sel!(tick:)) };
        // Up to 120 Hz on ProMotion screens (needs CADisableMinimumFrameDurationOnPhone).
        link.setPreferredFrameRateRange(CAFrameRateRange {
            minimum: 30.0,
            maximum: 120.0,
            preferred: 120.0,
        });
        // SAFETY: the main run loop, on the main thread.
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        let _ = view.ivars().link.set(link);
        view
    }

    /// Restarts the display link (Rust asked for a frame).
    pub fn wake(&self) {
        if let Some(link) = self.ivars().link.get() {
            link.setPaused(false);
        }
    }

    fn metal_layer(&self) -> Retained<CAMetalLayer> {
        // SAFETY: `layerClass` is CAMetalLayer.
        unsafe { Retained::cast_unchecked(self.layer()) }
    }

    /// Reports the size in points and the screen scale, and sizes the
    /// drawable in pixels.
    fn update_size(&self) {
        let Some(window) = self.window() else {
            return;
        };
        let scale = window.screen().scale();
        self.setContentScaleFactor(scale);
        let layer = self.metal_layer();
        let size = self.bounds().size;
        layer.setContentsScale(scale);
        layer.setDrawableSize(objc2_core_foundation::CGSize::new(
            (size.width * scale).round(),
            (size.height * scale).round(),
        ));
        host::frame::resize(size.width as f32, size.height as f32, scale as f32);
    }

    fn send(&self, phase: i32, touch: &UITouch) {
        let p = touch.locationInView(Some(self));
        host::touch::update(phase, p.x as f32, p.y as f32);
    }

    fn end_touch(&self, touches: &NSSet<UITouch>, phase: i32) {
        let mut active = self.ivars().touch.borrow_mut();
        if active.as_ref().is_some_and(|t| touches.containsObject(t)) {
            let t = active.take().unwrap();
            self.send(phase, &t);
        }
    }

    /// Cancels a touch the system took over (a home swipe, an alert), in
    /// case UIKit never delivers its end.
    pub fn cancel_touch(&self) {
        if let Some(t) = self.ivars().touch.borrow_mut().take() {
            self.send(phase::CANCEL, &t);
        }
    }
}

define_class!(
    // SAFETY: UIViewController has no subclassing requirements; no Drop impl.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    pub struct MorphoViewController;

    impl MorphoViewController {
        #[unsafe(method(loadView))]
        fn load_view(&self) {
            let mtm = self.mtm();
            let view = MorphoView::new(mtm, host::system::screen_bounds(mtm));
            self.setView(Some(&view));
            host::set_view(view);
            self.report_appearance();
            host::system::report_locale();
        }

        /// Light or dark changed in Settings or Control Centre.
        #[unsafe(method(traitCollectionDidChange:))]
        fn trait_collection_did_change(&self, previous: Option<&UITraitCollection>) {
            // SAFETY: UIViewController's own traitCollectionDidChange:, given the
            // optional trait collection UIKit passed us.
            let _: () = unsafe { msg_send![super(self), traitCollectionDidChange: previous] };
            self.report_appearance();
        }

        /// Status bar text that reads on the app: dark on a light app,
        /// light on a dark one.
        #[unsafe(method(preferredStatusBarStyle))]
        fn preferred_status_bar_style(&self) -> UIStatusBarStyle {
            if host::system::dark() {
                UIStatusBarStyle::LightContent
            } else {
                UIStatusBarStyle::DarkContent
            }
        }
    }
);

/// Dynamic Type's text size as a factor of the default (Large): body text is
/// 17 pt at Large, 14 at Extra Small, 23 at XXX Large, up to 53 for the
/// largest accessibility size (Morpho caps the factor at 2).
fn content_size_scale(category: &str) -> f32 {
    match category.trim_start_matches("UICTContentSizeCategory") {
        "XS" => 14.0 / 17.0,
        "S" => 15.0 / 17.0,
        "M" => 16.0 / 17.0,
        "XL" => 19.0 / 17.0,
        "XXL" => 21.0 / 17.0,
        "XXXL" => 23.0 / 17.0,
        "AccessibilityM" => 28.0 / 17.0,
        "AccessibilityL" => 33.0 / 17.0,
        "AccessibilityXL" => 40.0 / 17.0,
        "AccessibilityXXL" => 47.0 / 17.0,
        "AccessibilityXXXL" => 53.0 / 17.0,
        _ => 1.0,
    }
}

impl MorphoViewController {
    /// Tells the app whether the system is light or dark, and the status
    /// bar to match.
    fn report_appearance(&self) {
        // SAFETY: reading a property of the view controller's own trait
        // collection, on the main thread.
        let style = unsafe { self.traitCollection().userInterfaceStyle() };
        let dark = style == UIUserInterfaceStyle::Dark;
        host::system::appearance(dark);
        // SAFETY: as above.
        let category = unsafe { self.traitCollection().preferredContentSizeCategory() };
        host::system::font_scale(content_size_scale(&category.to_string()));
        host::system::report_reduce_motion();
        self.setNeedsStatusBarAppearanceUpdate();
    }

    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `init` calls the designated `initWithNibName:bundle:` with nil.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    pub struct MorphoSceneObserver;

    impl MorphoSceneObserver {
        #[unsafe(method(didActivate:))]
        fn did_activate(&self, _n: &NSNotification) {
            host::system::report_reduce_motion();
            host::system::report_locale();
            host::lifecycle::changed(host::lifecycle::ACTIVE);
        }

        #[unsafe(method(willDeactivate:))]
        fn will_deactivate(&self, _n: &NSNotification) {
            host::touch::cancel();
            host::lifecycle::changed(host::lifecycle::INACTIVE);
        }

        #[unsafe(method(didEnterBackground:))]
        fn did_enter_background(&self, _n: &NSNotification) {
            host::lifecycle::changed(host::lifecycle::BACKGROUND);
        }

        #[unsafe(method(willEnterForeground:))]
        fn will_enter_foreground(&self, _n: &NSNotification) {
            host::lifecycle::changed(host::lifecycle::INACTIVE);
        }

        /// The keyboard moved: tell the app how much of the screen's bottom
        /// it covers (hosts.md §5).
        #[unsafe(method(keyboardWillChangeFrame:))]
        fn keyboard_will_change_frame(&self, n: &NSNotification) {
            let Some(info) = n.userInfo() else { return };
            // SAFETY: the key is a valid NSString constant.
            let key = unsafe { objc2_ui_kit::UIKeyboardFrameEndUserInfoKey };
            let Some(value) = info.objectForKey(key) else { return };
            // SAFETY: the value under this key is an NSValue holding a CGRect.
            let frame: CGRect = unsafe { msg_send![&*value, CGRectValue] };
            let mtm = self.mtm();
            let screen = host::system::screen_bounds(mtm);
            let covered = (screen.size.height - frame.origin.y).max(0.0);
            host::system::keyboard_inset(covered as f32);
        }
    }
);

impl MorphoSceneObserver {
    /// Observes the scene lifecycle notifications. The notification centre
    /// does not retain observers: keep the returned object.
    pub fn register(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: NSObject's `init`.
        let observer: Retained<Self> = unsafe { msg_send![super(this), init] };
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: each selector exists on the observer and takes one
        // NSNotification; the observer outlives the registrations.
        unsafe {
            for (selector, name) in [
                (sel!(didActivate:), UISceneDidActivateNotification),
                (sel!(willDeactivate:), UISceneWillDeactivateNotification),
                (
                    sel!(didEnterBackground:),
                    UISceneDidEnterBackgroundNotification,
                ),
                (
                    sel!(willEnterForeground:),
                    UISceneWillEnterForegroundNotification,
                ),
                (
                    sel!(keyboardWillChangeFrame:),
                    objc2_ui_kit::UIKeyboardWillChangeFrameNotification,
                ),
            ] {
                center.addObserver_selector_name_object(&observer, selector, Some(name), None);
            }
        }
        observer
    }
}
