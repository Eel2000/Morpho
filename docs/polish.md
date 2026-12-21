# Morpho polish (M4) — design

**Status: proposed on 2026-12-10.** Nothing in this document is built yet. It turns M4's list (architecture.md §17, controls.md §7–8) into a plan and the choices it needs; the choices are in §10, each with a recommendation.

M4's goal: **an experimental release.** `cargo install morpho-cli`, `morpho new my_app`, and the app runs on Android and iOS with Morpho from crates.io (one dependency, `morpho-ui`), with controls that look and move like the platform's, its own fonts and animations, and the system's date, time, file and folder pickers.

M4's work goes to `phase/m4` (CONTRIBUTING.md), which reaches `staging` once tried on phones and approved.

## Contents

1. [Scope and order](#1-scope-and-order)
2. [Theme and colour](#2-theme-and-colour)
3. [Fonts](#3-fonts)
4. [Icons](#4-icons)
5. [Animations](#5-animations)
6. [Platform styles](#6-platform-styles)
7. [Date and time pickers](#7-date-and-time-pickers)
8. [File and folder pickers](#8-file-and-folder-pickers)
9. [Shipping: `morpho-ui`, `morpho-cli`, crates.io, budgets](#9-shipping-morpho-ui-morpho-cli-cratesio-budgets)
10. [Decisions](#10-decisions)
11. [Testing](#11-testing)
12. [Accessibility](#12-accessibility-added-2026-12-11)
13. [Permissions and notifications](#13-permissions-and-notifications-added-2026-12-11)
14. [Watch mode: a hot restart](#14-watch-mode-a-hot-restart-added-2026-12-11)
15. [Overscroll: stretch and bounce](#15-overscroll-stretch-and-bounce-accepted-2026-12-11)

## 1. Scope and order

Five slices, each a few pull requests into `phase/m4`:

| Slice | Contents | Why this order |
|---|---|---|
| **M4a** Foundations | Theme and colour tokens, dark mode, dynamic colour (§2); fonts (§3); public icons (§4) | Every control reads colours, fonts and icons; M3's controls hard-code them today |
| **M4b** Motion | The animation API (§5) | Styles need it: a switch's thumb, the iOS press highlight, a text field's floating label |
| **M4c** Styles | `ButtonStyle` and `button(label(..))`, the Cupertino press highlight, text field styles, animated toggles, large titles and toolbar icons (§6) | Built on M4a and M4b |
| **M4d** Pickers | `date_picker`, `time_picker` (§7); file and folder pickers (§8) | Independent of M4c; the file pickers need new host bridges |
| **M4e** Shipping | `morpho-ui`, `morpho-cli` with `morpho new`, publishing on crates.io, budgets in CI (§9) | Can start at any time: it touches packaging, not the UI. The release is cut once the other slices are in |

M4e can run in parallel with the others; I propose to start it right after M4a so `morpho new` is tried early.

## 2. Theme and colour

Today each control has its own `mod material { .. }` and `mod cupertino { .. }` colour constants, and apps stay light in dark mode.

- **`Theme`**, provided like any service: `app(root).theme(Theme::platform().accent(Color::rgb(..)).dynamic_color(true))`. `Theme::material()` and `Theme::cupertino()` force one look on both platforms. A subtree can take another theme with `.theme(..)` (it is a `provide`).
- **Colour roles**, read in a body with `colors()`: Material 3's scheme (`primary`, `on_primary`, `primary_container`, `secondary_container`, `surface`, `surface_container`…, `outline`, `error`) generated from the accent with Material's tonal palettes; on iOS the system colours (`systemBlue` as the default accent, `label`, `secondaryLabel`, `separator`, `systemGroupedBackground`…), mapped to the same role names so a control asks for a role, not a platform colour.
- **Dark mode:** the hosts report the system's appearance (Android `uiMode`, iOS `userInterfaceStyle`) and its changes; `colors()` is reactive, so a switch redraws what reads it. `Theme::platform().appearance(Appearance::Light | Dark | System)`.
- **Dynamic colour** (Android 12+): the Kotlin host reads the wallpaper palette (`system_accent1_*`, `system_neutral1_*`) and sends it once at start and on change; `.dynamic_color(true)` uses it instead of the accent.
- The M3 controls move from their constants to `colors()`: a mechanical change, one pull request per file, with their tests run in both appearances.
- `Color::PRIMARY` and friends, which exist today as fixed colours, are replaced by the roles.

**Built (M4a part 1):** `crates/morpho-core/src/theme.rs`.
- `Theme::platform() | material() | cupertino()` with `.accent(..)`, `.appearance(..)`, `.dynamic_color(..)`; `app(root).theme(..)` for the app, `.theme(..)` on a view for its subtree's colours.
- `colors()` gives a `ColorScheme`: Material 3's roles (`primary` … `scrim`) plus `separator`, `fill` and `grouped_background`. Without an accent: Material's baseline light and dark schemes exactly, and iOS's system colours light and dark. With an accent or the wallpaper: Material's tonal-spot scheme from tonal palettes, computed in CIELAB (same tones as Material's HCT, close hues).
- `appearance()`; the hosts report the system's: Android (`uiMode`, with the wallpaper's 65 palette colours on Android 12+, protocol 7), iOS (`traitCollectionDidChange:`), the desktop preview (winit's theme). The bar icons and the iOS status bar follow.
- The window is drawn in `surface`, and text without a colour of its own in `on_surface` (`Color::TEXT` now means "the theme's text colour").
- The controls use the roles (M4a part 2): each control's `material` and `cupertino` colours are now functions of `colors()`. Where iOS has a colour no role holds (the green switch, the translucent bars, the menu's grey), `light_dark(light, dark)` gives the system's two values. In light mode Material controls keep their colours, except page surfaces, which move from white to Material's `surface` (`#FEF7FF`) like the window.
- A theme change (light or dark, the wallpaper, the app's theme) runs every component again: views read colours while they are built, where no state read is tracked, and themes change rarely. A view built once outside any component (straight in `app(|| ..)`'s root) keeps its colours: put screens in components, as `#[component]` does.

## 3. Fonts

Today text is drawn in the system font (Skia's font manager), with a size, a colour and bold.

- **Text styles:** `.font(Font::Title)` picks a style of the platform's type scale: Material 3's (`display`, `headline`, `title`, `body`, `label`, each large, medium, small) and iOS's text styles (`largeTitle`, `title`, `headline`, `body`, `callout`, `footnote`, `caption`). A shared enum maps both (§10, decision 3).
- **Weights and italics:** `.font_weight(FontWeight::Medium)` (100 to 900), `.italic()`. `.bold()` stays as a shortcut.
- **System font size:** the hosts report Android's font scale and iOS's Dynamic Type size; styled text follows it, capped as the platforms cap it. `.font_size(..)` stays fixed unless `.scales_with_system(true)`.
- **Custom fonts:** files bundled with the app, registered on the app: `app(root).font(FontFamily::new("Inter").regular(include_bytes!("../assets/Inter-Regular.ttf")).bold(include_bytes!(..)))`, or a variable font with one file. Then `.font_family("Inter")` on a text, or `Theme::platform().font_family("Inter")` for every control. TTF and OTF.
- **How:** core keeps the families (names and bytes) and gives them to the text system (`TextSystem::register_font`), so core stays free of Skia. `morpho-skia` registers them in a `TypefaceFontProvider` in front of the system font manager, so a missing character falls back to the system's fonts (emoji, scripts the custom font lacks).
- `morpho new` creates `assets/fonts/`; the CLI does not need to package fonts (they are in the binary through `include_bytes!`).

**Built (M4a part 3):** `crates/morpho-core/src/font.rs`, and the Skia text system.
- `text(..).font(Font::Title)` (eleven styles, each mapped to Material's type scale and iOS's text styles), `.font_weight(FontWeight::MEDIUM)`, `.italic()`, `.font_family("Inter")`; `TextStyle` gains `weight`, `italic` and `family` (`bold` stays, as weight 700 at least).
- `app(root).font(FontFamily::new("Inter").regular(..).bold(..))` bundles a family (TTF or OTF, static faces or `.variable(..)`); `Theme::platform().font_family("Inter")` makes it every text's default. Skia loads the families into a `TypefaceFontProvider` in front of the system's fonts, so missing characters fall back to the system.
- The system font size: Android's `fontScale` (protocol 8) and iOS's Dynamic Type category reach `font_scale()`, capped at 2; `Font` styles follow it and every component runs again when it changes. `.font_size(..)` stays fixed.
- Not yet: the controls still use fixed sizes (they move to `Font` styles with the platform styles, M4c); line heights per style.

## 4. Icons

Today icons are internal line `Glyph`s (polylines), with thirteen shapes.

- **Public icons:** `Icon::Home`, `Icon::Search`, `Icon::Settings`… and `icon(Icon::Home)` as a view, sized and tinted like text (`.size(..)`, `.color(..)`). Controls that take an icon (`tab`, `label`, `menu`, `button`) take an `Icon`; `Glyph`s convert into one, so M3 code keeps working.
- **Source:** a subset of **Material Symbols** (Apache 2.0) on both platforms, drawn from their outline paths, not a font: a build step turns the chosen SVGs into path data in `morpho-core`. Each icon is a few hundred bytes; the set starts with the ~150 most used and grows on request.
- **Drawing:** a new draw command, `FillPath`, with Bézier curves (the polylines of `StrokePath` cannot draw Material's shapes). Core holds the path data; Skia fills it.
- **SF Symbols on iOS:** their licence allows drawing them only through Apple's frameworks. They need a native image per icon and size (`UIImage(systemName:)` rendered to a bitmap by the host). I propose to leave them after M4 (§10, decision 4): Material Symbols on both is consistent and far simpler.
- **App icons:** `Icon::path("M12 2L…")` takes SVG path data, for an app's own icons.

**Built (M4a part 4):** `view/symbols.rs` and `view/icon.rs`.
- `Icon`: 50 Material Symbols to start (`Icon::Home`, `Search`, `Settings`, `Person`, `Add`, `Close`, `Check`, arrows and chevrons, `Menu`, `MoreVert`, `Edit`, `Delete`, `Share`, `Favorite`, `Star`, `Info`, `Warning`, `Error`, `Notifications`, `Mail`, `Call`, …), outlined, from Google's repository (Apache 2.0, `crates/morpho-core/icons/`); `Icon::Glyph(..)` (a `Glyph` converts); `Icon::path(svg, width, height)` for an app's own.
- `icon(Icon::Search).icon_size(20.0).color(..)` as a view: 24 wide in `on_surface` by default. `tab`, `label` and `menu` take any `Icon`.
- Drawing: a new `DrawCmd::FillPath` carries the SVG path data, its offset and scale; Skia parses it (`Path::from_svg`) and fills it. The icon is as large as fits its box, centred.
- Not yet: filled variants (`Favorite` filled), more symbols (added on request: copy the path, add a variant), SF Symbols on iOS.

## 5. Animations

Today transitions are internal (`Transition`, `Curve`, read against the app's clock) and drive layers, sheets, navigation and swipe rows. M4 makes them public.

**Values and specs**

- `Animatable`: values that can be interpolated: `f32`, `Color`, `(f32, f32)`, `Size`, `Insets`, and apps' own types (a `lerp`).
- `Animation`: `Animation::tween(seconds).curve(Curve::Standard)`, `Animation::spring()` (with `.stiffness(..)` and `.damping(..)`; the default is critically damped like SwiftUI's `.smooth`), `.delay(..)`, `.repeat(Repeat::Forever)`, `.autoreverse()`. Curves: linear, ease in, out and in-out, Material's standard and emphasized, iOS's ease out, and `Curve::bezier(x1, y1, x2, y2)`.

**Three ways to animate**, from the most direct to the most automatic:

1. **`animate(target, animation)`** in a body, like Compose's `animate*AsState`: returns an `Animated<T>` that moves towards `target` whenever the body passes a new one. It is a deferred read: given to a modifier that accepts one (`.opacity(..)`, `.offset(..)`, `.scale(..)`, `.rotation(..)`, `.background(..)`, `.width(..)`/`.height(..)`), it updates only that node each frame, without running the body. `.get()` reads it in a body (which then runs each frame).
2. **`.animation(animation, value)`**, like SwiftUI's: when `value` changes, this view's modifiers (offset, opacity, scale, colours, size, padding) move from their old values to their new ones instead of jumping.
3. **`.transition(Transition::fade().and(Transition::slide(Edge::Bottom)))`** on a view that appears or disappears (an `Option`, an `if`, a `for_each` row): it comes in and goes out with the transition. A view that goes is kept on screen, inert, until its exit ends, as layers are today.

Plus `animation_controller()` for gestures and sequences: a value a finger can drive and release with its velocity (the swipe rows' and sheets' machinery, made public).

- **Interruptible:** a new target starts from the current value and, for springs, the current velocity.
- **Cost:** the app asks for frames only while something moves; deferred modifiers repaint (or relayout, for sizes) without recomposition.
- New drawing modifiers: `.opacity(..)`, `.scale(..)`, `.rotation(..)` (the `PushLayer` command already supports opacity and scale; rotation is added).
- Reduced motion: when the system asks for it (Android's animator scale at 0, iOS's Reduce Motion), tweens finish at once and springs become short fades.

**Built (M4b part 1):** `crates/morpho-core/src/animation.rs`. `Animatable` (for `f32`, `(f32, f32)`, `Size`, `Insets` and `Color`; an app's own type gives its numbers), `Animation::tween/spring` with `.curve`, `.stiffness`, `.damping`, `.delay`, `.repeat(Repeat::..)` and `.autoreverse()`, and `animate(target, animation)`. In this part `animate` returns the value itself, so the body runs again each frame while it moves (a tick state the app bumps at the start of each frame); the deferred `Animated<T>` that updates a single node comes with part 2. A new target starts from the current value and a spring keeps its velocity. The app asks for frames only while a value moves. `.opacity(..)`, `.scale(..)` and `.rotation(..)` are new drawing modifiers (`PushLayer` gains `rotation`, drawn by Skia). `reduce_motion()` and `App::set_reduce_motion` make `animate` jump to each target; the hosts do not report the system setting yet. Then part 2 (below).

**Built (M4b part 2):** `animation_controller(initial)` gives a handle that handlers move: `snap_to`, `animate_to`, `animate_to_with_velocity` (a released finger's speed), `stop`, `value`, `target`, `velocity` and `is_running`. Moving it starts the component's body again. `.transition(Transition::fade().and(Transition::slide(Edge::Bottom)))` works on views inside an optional view (`cond.then(|| ..)`); a `.transition` placed before other modifiers still counts. `Transition` covers `fade`, `scale(from)`, `slide(edge)`, `offset(x, y)`, `.and(..)` and `.animation(..)` (default: a 0.25 s standard tween). A view coming in is drawn with the transition's effect (a node field the tree steps each frame); `PushLayer` gains an `offset`. A view going out does not stay in the tree. Instead, a picture of it, its drawing commands taken before teardown, is drawn on the empty node that takes its place, following its parent, until the exit ends. It takes no input, and what follows it moves up at once (SwiftUI's behaviour; Compose's shrinking is not done). The first build of a screen shows views without their transition. With reduced motion, transitions become a 0.15 s fade. The hosts now report the setting: Android's "Remove animations" (`ANIMATOR_DURATION_SCALE` at 0, read again on resume, JNI protocol 9) and iOS's Reduce Motion (read with the traits and when the scene becomes active). The gallery has an Animations screen. Still to come: `.animation(animation, value)`, the deferred `Animated<T>` reads, and transitions on `for_each` rows and `AnyView` branches.

**Scroll-driven effects and Material 3 Expressive motion (added 2026-12-10, built in M4b part 3):**

- `.parallax(speed)` inside a scroll moves a view at `speed` times the scroll's speed: 1 normal, 0.5 half speed (a header image behind the content), 0 fixed.
- `.scroll_effect(|phase| VisualEffect::IDENTITY.opacity(..).scale(..).rotation(..).offset(..))`, like SwiftUI's `scrollTransition` and `visualEffect`. A `ScrollPhase` gives:
  - the scroll offset;
  - the view's position and length;
  - the visible length;
  - `progress()`: 0 while wholly visible, towards -1 or 1 as it leaves past the start or end edge;
  - `center()`;
  - since §15, `overscroll`: how far the content is pulled past an edge.
- Both are read while painting, so scrolling never runs a body: rows that fade or shrink at the edges, carousels that scale the centred card, a header that fades as it scrolls away.
- `scroll(..).scroll_offset(state)` mirrors the offset in a state after each frame that moved it. Setting the state scrolls there. This is for what needs layout (a collapsing bar).
- Android 16 draws with **Material 3 Expressive**, whose motion is spring physics. `Animation::spatial(MotionSpeed::Fast | Default | Slow)` (position, size) and `Animation::effects(..)` (colour, opacity) use its six spring tokens.
  - In the app's `MotionScheme`, `Expressive` (the default) has spatial springs that overshoot a little: 800/0.6, 380/0.8 and 200/0.8 (stiffness/damping).
  - `Standard` gives 1400, 700 and 300 at 0.9.
  - Effects are 3800, 1600 and 800 at 1 in both.
  - On iOS both become critically damped springs of 0.3, 0.5 and 0.7 s, like SwiftUI's.
  - The controls move to these tokens with M4c.
- Still to come: a ready-made header that stretches when the content is pulled past its start, and `.parallax` relative to the view's own place (cards in a list). `.scroll_effect` covers both meanwhile; `ScrollPhase`'s `overscroll` (§15) gives how far the content is pulled past its edge.

### Press feedback (added 2026-12-10)

What the platforms do today:

- **Android:**
  - Compose separates the press from its *indication*. A ripple can be bounded (from the finger, clipped to the shape) or unbounded (round, from the centre, for icon buttons), with its own colour and radius. The pressed state layer is 10 %.
  - The Material 3 navigation bar shows the press and the selection on the 64 × 32 pill around the icon, not on the whole item. The pill grows in when a tab is selected.
  - Material 3 Expressive (Android 16) adds a pressed shape: buttons morph to squarer corners while pressed, on springs.
- **iOS:**
  - System buttons dim while highlighted and fade back.
  - Table and menu rows turn grey while pressed, then fade.
  - iOS 26's interactive Liquid Glass controls shrink a little on press and bounce back on a spring.

What Morpho had: one ripple over the whole tappable view on Android, and the whole view dimming on iOS. A tab ripples across its full width, and the selection pill jumps.

**Built:**

- `PressEffect` sets how a press shows, with `.clickable(..).press_effect(..)` or `button(..).press_effect(..)`:
  - `ripple()` and `unbounded_ripple()`, with `.ripple_color(..)`;
  - `highlight(color)`, a fill behind the content;
  - `dim(amount)`;
  - `scale(factor)`, on a spring;
  - `morph(radius)`, the pressed shape on a spring;
  - `none()`;
  - `.and(..)` combines effects.
- `.press_target()` on a part of a tappable view makes the effect draw there: the icon rather than the row.
- Scales and shapes go in on a firm spring and come back on Material 3 Expressive's fast spatial spring (iOS: a light bounce), so they overshoot slightly. A quick tap still shows the whole effect.
- **Defaults:**
  - Material: the ripple. With the Expressive scheme, filled, tonal and outlined buttons also morph from the pill to 8 (16 for large).
  - iOS: dimming, except that filled, tonal and outlined buttons shrink to 96 % and dim 20 %, and menu rows turn grey.
- The Material navigation bar ripples only on the pill, and the selected pill grows in on a spring (scale from 40 % with a fade).
- The gallery's buttons page shows an icon-only ripple, a card that shrinks and a row that changes colour.
- Still to come:
  - iOS list rows' grey highlight that stays until the next screen shows;
  - the Liquid Glass shimmer and touch-point light;
  - haptics on press (both platforms);
  - the indicator sliding between tabs (Material 3 Expressive's moving indicator), instead of fading in.

## 6. Platform styles

controls.md §1 asks for the full platform look on the controls people touch most. M4c brings the ones still drawn the Material way on iOS or not styled at all.

- **Buttons:** `ButtonStyle::Filled | Tonal | Outlined | Text | Plain` (controls.md §4), each drawn per look, and custom styles (`impl ButtonStyle`, a `body(ButtonConfig)` given the label, `pressed`, `enabled` and role). `button(..)` takes a string, a `label(..)` or an `Icon` (an icon button needs `.accessibility_label(..)`). `.button_size(..)`, `.disabled(..)` (38 % on Material, the secondary colour on iOS). Menus' items get their icons.
- **Press feedback per look:** Material's ripple; on iOS the highlight (the pressed content dims and springs back), for buttons, `.clickable` and rows.
- **Text fields:** `TextFieldStyle::Filled | Outlined` with Material's floating label (it moves up and shrinks, animated) and supporting text; on iOS the rounded border and plain styles. `.label("Email")`, `.supporting_text(..)`, `.error(..)`.
- **Toggles:** the switch's thumb slides and grows (Material) or slides with a spring (iOS); the checkbox's mark draws in.
- **Navigation bar:** large titles (`.navigation_title_mode(TitleMode::Large)`), collapsing as the content scrolls on iOS; leading toolbar items; icons in toolbar actions.
- **Tabs and segmented pickers:** Material's fade when switching tabs; the iOS segmented pill slides.

**Built (M4c part 1):** `ButtonStyle::Filled | Tonal | Outlined | Text | Plain` (`.button_style(..)`), drawn per look: Material's filled, tonal (secondary container), outlined and text buttons; on iOS `.borderedProminent`, `.bordered` (the tint at 15 %) and `.borderless`. `.button_size(ButtonSize::Small | Regular | Large)`. `.disabled(true)` fades the button (38 % on Material, 30 % on iOS) and ignores taps without passing them on. `Role::Destructive` now colours a button on its own too (the error colour). `.background(..)` and `.color(..)` still override the style. On iOS a pressed button, `.clickable` view, toolbar action or segment dims to 35 % and brightens back, instead of the ripple. Six tests. Still to come in M4c: custom `impl ButtonStyle`, `button(label(..))` and icon buttons, text field styles, the animated toggle, large titles and toolbar icons, the tab fade and sliding segment; on iOS, menu rows should get the grey row highlight rather than the dim.

### Elevation and shadows (added 2026-12-10, built in M4c part 2)

- **Platforms:**
  - Material 3 draws elevation as two shadows (a tight key shadow and a wider ambient one) at levels 0, 1, 3, 6, 8 and 12 dp. Its elevated button rests at level 1, and the FAB at level 3.
  - iOS uses few shadows. Floating controls (iOS 26's glass buttons, cards) get one soft shadow.
- **API:**
  - `.elevation(dp)` draws Material's shadows for a level (values between levels blend) under the box of everything written before it, with its corners.
  - `.shadow(Shadow::new(color).offset(x, y).blur(r).spread(s))` draws any shadow; `Shadow::soft()` is iOS's.
  - `Shadow::material(dp)` gives the pair for a level.
  - Skia draws `DrawCmd::Shadow` as a blurred rounded rectangle (blur radius = 2σ, as in CSS).
- **Buttons have it built in:**
  - New `ButtonStyle::Elevated`: a light container at level 1 on Material.
  - On iOS, filled and elevated buttons get the soft shadow.
  - `PressEffect::lift(dp)` raises a view while pressed, on the press spring. On Material, filled, tonal and elevated buttons rise by 1 level while pressed. Material 3's spec keeps the filled button flat when pressed; we lift it so buttons feel raised, as asked.
  - `button(..).elevation(dp)` overrides the default on either look.
  - Disabled buttons are flat.
- **Gallery:** the buttons page shows an elevated button and one raised to 6.

**Built (M4c part 3): moving controls.**

- **Switch:**
  - The thumb slides on the fast spatial spring: a little bounce on Material 3 Expressive, iOS's spring on iOS.
  - On Material it grows from 16 to 24 as it goes.
  - The track's colour and outline cross-fade on the fast effects spring.
- **Checkbox:** the box fills and the check grows in.
- **iOS segmented picker:** the white pill (now with a soft shadow) slides to the chosen segment on iOS's default spring. It is laid out under the titles, between weighted gaps.
- **Springs catching up:** springs in `animate` now catch up a gap of up to 1 s between frames.
- Still to come in M4c:
  - the pressed thumb growing to 28;
  - Material's segmented check animating in;
  - the fade between tabs;
  - text field styles;
  - large titles and toolbar icons;
  - icon and label buttons, and custom `ButtonStyle`.

### Text areas that stop growing (added 2026-12-10)

A multiline field grew with every line and pushed the page down. Android (`maxLines`) and iOS (`lineLimit(2...6)`) both let a text area grow to a limit and then scroll its text inside.

**Built:**

- `text_field(..).multiline(min).max_lines(max)` grows from `min` to `max` lines, then stops. Without `max_lines` it still grows with all its text, as in Compose and SwiftUI.
- **How the tree handles it:**
  - The field measures how much of its text does not fit. The tree then treats the field's node as a vertical scroll of that length: it shows up in `scrolls_at`, wheels and drags scroll it, and its offset is mirrored to the field for drawing, taps and the caret.
- **Caret:** the caret is revealed from the inside out. The text area scrolls first, then each scroll around it, so typing on the last line keeps that line in view.
- **Drag hand-off:** a drag picks the innermost scroll that can still move that way, so a text area at its end hands the drag to the page. A pull to refresh at the top still takes it.
- **Examples:** the gallery's note grows from three to six lines; the todo description from three to eight.

**Built (M4c part 4): text field styles.**

- `.text_field_style(TextFieldStyle::Outlined | Filled | Plain)`:
  - **Outlined:** Material's outlined field (as before), iOS's rounded border.
  - **Filled:** Material's filled field (the highest container, 4 corners, a line along its bottom, 2 px in the accent while focused); iOS's grey rounded field.
  - **Plain:** the text alone.
- **`.label("Email")` on Material** rests in the empty field at full size. When the field is focused or filled it floats up to 12, over a gap in the outline (or inside the top of a filled field), in 150 ms on the standard curve (at once with reduced motion). The placeholder shows only once the label is up. On iOS, where fields have no floating labels, the label stands in for a missing placeholder.
- **`.supporting_text(..)`** draws a line of help under the field.
- **`.error(Option<String>)`** turns the outline, line and label to the error colour and shows the message in place of the help.
- A field's box is refreshed when its style, label or error changes.
- **Gallery:** the fields page has an email field (label, help and a live error) and a filled city field.

## 7. Date and time pickers

Drawn by Morpho in each look, like the other controls (native pickers are the "native later" column of controls.md).

- **`date_picker(selection, ..)`** with `.range(..)` and `DatePickerStyle::Compact` (a field showing the date that opens the picker: Material's modal date picker, iOS's calendar in a popover) or `Graphical` (the calendar inline). Material's input mode (typing the date) is in the dialog.
- **`time_picker(selection)`**: Material's time picker dialog (the dial, and typing); on iOS a compact field opening a popover. The iOS wheel style is after V1 (controls.md §9), so its popover shows two scrolling columns, hours and minutes (§10, decision 6).
- **Dates without a big dependency:** core has small `Date` and `Time` types; with the `chrono` feature they convert to and from `chrono::NaiveDate` / `NaiveTime`.
- **Locale:** the hosts report the device locale; month and day names, the first day of the week, the order of day, month and year, and 12- or 24-hour time follow it. The names come from the platform at start (Android's `DateFormatSymbols`, iOS's `DateFormatter`), so core carries no locale data.

**Built (M4d part 1):**

- The pickers are their own crate, `morpho-pickers`, written on core's public API; `morpho-ui` re-exports them. `Date` and `Time` live there, not in core.
- Core gained what they needed, public for any control: `.popover(show, || content)` (the popup of `menu`), `.on_touch(..)` (a finger's position inside a view, for the dial) and `locale()`.
- Android's host sends the locale through `nativeLocale` when the activity resumes and when the configuration changes (`java.text.DateFormatSymbols`, `DateFormat.getBestDateTimePattern`, `is24HourFormat`). iOS's reads `NSDateFormatter`, `NSCalendar` and `NSTimeZone` when the view loads and when the scene becomes active.
- The gallery's "Dates and times" page shows them.

## 8. File and folder pickers

The system's pickers, not drawn by Morpho: they give access to files the app could not otherwise read (other apps' files, cloud providers, USB drives), and both platforms require them for that.

```rust
let files = use_ctx::<Files>();          // or files() in a body
spawn(async move {
    let filter = FileFilter::new().types(["image/*", "application/pdf"]).extensions(["md", "txt"]);
    if let Some(file) = files.pick_file(filter).await {
        let bytes = file.read().await?;   // read on the I/O thread
        name.set(file.name().to_string());
    }
    let many = files.pick_files(FileFilter::images()).await;           // Vec<PickedFile>
    let folder = files.pick_folder().await;                            // Option<PickedFolder>
    let saved = files.save_file("report.pdf", FileFilter::pdf()).await; // where to write
});
```

- **Filters:** MIME types (`image/*`, `application/pdf`), extensions (`md`, `csv`), or both, and shortcuts (`FileFilter::images()`, `videos()`, `audio()`, `pdf()`, `text()`). Android filters by MIME type (`EXTRA_MIME_TYPES`): extensions are turned into MIME types with Android's table, and a picked file whose extension does not match is still checked after the pick (Android's picker cannot filter by extension, so a file of an unknown type can show; §10, decision 7). iOS turns both into `UTType`s (`UTType(mimeType:)`, `UTType(filenameExtension:)`), which its picker filters exactly.
- **Files:** a `PickedFile` has a name, a size, a MIME type, and `read()` / `open()` (a reader); on Android through the `ContentResolver`, on iOS through a security-scoped URL. `write(..)` on a file from `save_file` (Android's `ACTION_CREATE_DOCUMENT`, iOS's export mode).
- **Folders:** `pick_folder()` (Android's `ACTION_OPEN_DOCUMENT_TREE`, iOS's picker on `.folder`) gives a `PickedFolder` that lists its entries (files and subfolders, filterable), reads, creates and deletes files inside it.
- **Keeping access:** `folder.keep()` returns a string to store (Android's persisted URI permission, iOS's bookmark data); `Files::reopen(..)` gives the folder back after a restart, or `None` if access was withdrawn.
- **How:** a new host bridge: core sends a request (kind, filters, multiple) and awaits the answer the host sends back (`App::files_picked(id, result)`), like the keyboard bridges. Kotlin: a `MorphoFiles` component with activity results; iOS: a `UIDocumentPickerViewController` delegate in the Rust host (objc2). Reads and writes run on the I/O thread (`morpho-io`). The desktop preview uses the system's dialogs (`rfd`).
- **Crate:** `morpho-files`, so apps that do not pick files carry none of it (§10, decision 8).

**Built (M4d part 2):** `crates/morpho-files`, behind `morpho-ui`'s `files` feature. As designed, with these details.

- **The bridge is the plugins' one (§13), not core's.** The crate asks the host through `morpho_android::platform` or UIKit and awaits the answer; core has no `App::files_picked`. Inside the crate a `Host` trait separates the two platforms from the rest, and the tests put a fake one behind it.
- **A mismatch is an error when the file is used.** `pick_file` returns an `Option`, as above, so the `FileError::WrongType` of decision 7 comes from `read`, `open` and `write`, or from `file.check()` to know sooner. Only Android's picks are checked; iOS's picker filters exactly. An extension with two spellings counts as one (`jpg` and `jpeg`).
- **What Android's picker offers for an extension:** its MIME type and `application/octet-stream`, the type of files Android does not recognise. An extension without a MIME type lets every file through.
- **Reads and writes run on the I/O runtime's blocking threads**, not on the I/O thread itself: a file being downloaded from the cloud would otherwise hold up every HTTP request.
- **`open()` gives a `FileReader`**: `next().await` returns up to 64 KB at a time.
- **`save_file` on iOS** exports an empty file, then writes to the copy where the user put it. On both platforms the file exists, empty, from the moment the user confirms.
- **Folders:** `create` never replaces a file (`FileError::Exists`), and `delete` only takes a file listed or created in that folder. A subfolder is a `PickedFolder` too. iOS leaves out names that start with a dot.
- **A picker that cannot be shown** (a device without one, or a second picker over the first on iOS) is logged and counts as closed.
- **The desktop preview** has no pickers, and each call is cancelled at once: v1 is for phones, and `rfd` would be a new dependency.
- **The gallery's "Files and folders" page** opens images, PDFs and files by extension, saves a file, and reopens a folder after a restart.
- **Still to come:**
  - giving up a kept folder (`releasePersistableUriPermission`): Android keeps 512 per app at most;
  - reading a file as a `std::io::Read`, for crates that take one;
  - checks with cloud providers, and on a physical iPhone.

## 9. Shipping: `morpho-ui`, `morpho-cli`, crates.io, budgets

**`morpho-ui`**, the one crate an app depends on (decided 2026-12-10):

- Re-exports `morpho_core`'s prelude and views, and one `main!` macro that expands to the Android entry point, the iOS one, or the desktop preview by target. Apps stop listing `morpho-android` and `morpho-ios` per target.
- Features for the optional crates, re-exported under their names: `http`, `sqlite`, `files`, `io` (on by default: `io`).
- `use morpho_ui::prelude::*;`.

**`morpho-cli`** (the `morpho` command), which replaces `cargo xtask`:

| Command | Does |
|---|---|
| `morpho new my_app` | Creates the app (below); `--template stack \| tabs \| blank`, `--id com.example.my_app` |
| `morpho run android \| ios \| desktop` | Builds, installs and starts it (today's `xtask … run`, with the hot swap on Android) |
| `morpho build android \| ios` | A debug APK or simulator app |
| `morpho release android \| ios` | A signed AAB (Gradle) or an archive for the App Store (Xcode project, §10, decision 10) |
| `morpho doctor` | Checks the SDK, NDK, Java, Xcode and Rust targets, and says how to install what is missing |

- **`morpho new`** writes project-structure.md's layout: `Cargo.toml` (depending on `morpho-ui` from crates.io), `src/lib.rs`, `main.rs`, `routes.rs`, `theme.rs`, `pages/home.rs`, `components/`, `assets/` (an icon, `fonts/`), `android/` and `ios/` only for what the app overrides (manifest, icons, Info.plist), `.gitignore`, a README with the commands. It builds and runs as created.
- **The hosts come with the crates:** the Kotlin host, its resources and the Gradle template are packaged in the published `morpho-android` crate, the Swift template in `morpho-ios`. The CLI finds them through `cargo metadata` (the version the app resolved), so an app always gets the host matching its Morpho version, and no clone is needed.
- The xtask code moves into `morpho-cli`'s library; this repository keeps `cargo xtask` as a thin wrapper for its examples.

**Built (M4e part 2, 2026-12-11):**

- `crates/morpho-cli`, with the `morpho` binary. The xtask code moved there unchanged, apart from where it looks. `xtask` is now ten lines calling `morpho_cli::main_with("cargo xtask", args, Some("counter"))`.
- **Where things are** comes from `cargo metadata` (`layout.rs`): the workspace root, the target folder, the package of the current folder, each app's folder, and the hosts inside the `morpho-android` and `morpho-ios` packages. Those are the repository's copies in this repository, or cargo's registry copies for an app taking Morpho from crates.io, so an app gets the host of the Morpho version it resolved.
- **`morpho new NAME [--path DIR]`** writes the layout above: `Cargo.toml` with `morpho-ui` from crates.io (at the CLI's own version), `lib.rs` (a navigation stack and `morpho_ui::main!`), `main.rs` (the preview), `routes.rs`, `theme.rs`, `pages/home.rs` and `pages/details.rs`, `components/card.rs`, `assets/`, `.gitignore` and a README. It refuses a folder that is not empty, and names that Cargo, Android or iOS would reject. `--morpho-path` takes Morpho from a clone instead: a new CI job, "morpho new makes an app that builds", creates an app so and builds it.
- **`morpho doctor`** checks cargo, the Rust targets, the Android SDK, NDK, adb, a JDK and cargo-ndk, and on a Mac Xcode and xcrun. It says how to install what is missing and changes nothing.
- **`morpho android build|run|release` and `morpho ios build|run`** are xtask's commands. `--app` defaults to the package of the current folder.
- Not yet: `--template` and `--id` for `new`; `release` for an app outside the repository (it needs a Gradle project; `morpho new` does not write one yet); `run desktop` (it is `cargo run`).
- **Publishing:** `morpho-cli` is new on crates.io, so its first publish needs the API token (trusted publishing cannot create a crate). The publish workflow lists it last.

**crates.io:**

- All crates share one version, starting at `0.1.0`, published in dependency order (macros, core, skia, io, http, sqlite, files, android, ios, desktop, ui, cli) by a release workflow started by a tag: a pre-release (`-alpha`, `-beta`, `-rc`) tagged on `staging`, a release on `main` (the rule of 2026-12-10, docs/publishing.md).
- The names: `morpho-ui`, `morpho-cli` and the `morpho-*` crates are free today; `morpho` alone is taken. The maintainer's GitHub account is linked to crates.io (2026-12-10).
- **First publish, then trusted publishing:** crates.io cannot create a crate through trusted publishing, so each crate's first release is published with an API token (scopes `publish-new` and `publish-update`), stored as the repository secret `CARGO_REGISTRY_TOKEN` for a manually started workflow. After it, each crate gets this repository's release workflow as its trusted publisher (OIDC, no stored token), and the token is deleted.
- Each crate gets a README, `description`, `repository`, `keywords` and `categories`, and docs.rs builds (core and the platform crates build their docs on Linux).
- `skia-safe` downloads its prebuilt binaries at build time, as today; `morpho doctor` checks they are reachable.

**Budgets in CI** (architecture.md §13): a job builds the gallery's release APK (arm64) and the simulator app, and fails when Morpho's added size passes 7 MB compressed or grows more than 5 % from `staging`. Memory and start time are measured on an emulator in a nightly job and reported, not enforced, until we have numbers from real phones.

## 10. Decisions

Each with a recommendation; numbered for answers.

1. **Order of the slices:** M4a, M4b, M4c, M4d, with M4e started after M4a. *Recommended.*
2. **Colour roles instead of `Color::PRIMARY`-style constants.** The constants go; controls and apps read `colors()`. *Recommended:* one way to get a themed colour, reactive to dark mode.
3. **One text style enum mapping both type scales** (`Font::Title`, `Font::Body`…, each to the closest style of each platform), rather than two platform-specific enums. *Recommended:* app code stays the same on both platforms.
4. **Material Symbols on both platforms; SF Symbols after M4.** *Recommended:* SF Symbols need native rendering per icon.
5. **Animations: the three levels of §5** (`animate`, `.animation(..)`, `.transition(..)`) plus `animation_controller()`. *Recommended:* they cover Compose's and SwiftUI's common cases; keyframes and shared-element transitions are after V1.
6. **iOS time picker:** a popover with two scrolling columns until the wheel style (after V1). *Recommended.*
7. **Android extension filters:** turn extensions into MIME types and check the picked file again, returning an error for a mismatch. *Recommended:* the platform cannot do better.
8. **File pickers in their own crate, `morpho-files`.** *Recommended:* apps that do not use them carry no host code for them.
9. **Hosts packaged in the published crates and found with `cargo metadata`.** *Recommended:* host and library versions always match.
10. **iOS release builds through a generated Xcode project** (the App Store needs signing, entitlements and an archive that swiftc alone does not make); development builds keep today's Xcode-less path. *Recommended.*
11. **Publish an early `0.1.0-alpha.1` of the real crates** from `staging` once M3 is in it, rather than empty placeholders: it takes the names with working code (crates.io frowns on placeholder squatting) and lets `morpho new` be tried against crates.io early. *Recommended.*
12. **Budgets:** size enforced in CI, memory and start time reported nightly. *Recommended.*

## 11. Testing

- Core tests for the theme (roles in both appearances, dynamic colour), fonts (registration, fallback, weights through a test text system), icons (path data), animations (values at given times, interruption, springs' velocity, deferred modifiers updating without recomposition, transitions keeping a leaving view), each style and both pickers' layouts and gestures in both looks.
- The file pickers' bridge tested in core with a fake host; on phones by hand: images, PDFs and extension filters, a folder kept across restarts, a cloud provider.
- `morpho new` tested in CI: create an app outside the workspace, depending on the crates by path, and build it for Android and the iOS simulator.
- Each slice adds its screens to the gallery, and the phase is tried on both phones before it goes to `staging`.

## 12. Accessibility (added 2026-12-11)

Morpho draws with Skia, so the platforms' screen readers (TalkBack, VoiceOver) see one surface unless Morpho describes what is on it. Apps built on native views get this for free; a drawn UI has to bridge it, as Flutter does with its semantics tree.

**Built:**

- **The semantics** (`morpho_core::accessibility`): after each frame, `App::accessibility_nodes()` gives a flat list in reading order. Each node has an id, its frame, a role (text, header, button, link, image, text field, switch, checkbox, radio button, slider, tab, progress bar), label, value, hint, checked and selected states, and flags (actionable, focused, secure).
  - A tappable view is one node, labelled with the text inside it, like Compose's merged semantics. Tappable views inside it come after it, as nodes of their own.
  - A text field reads its label or placeholder, its text, and its error or help line.
  - Text elsewhere is read as it is.
  - Images and unlabelled icons are skipped.
  - Hidden, inert (covered screens) and `accessibility_hidden` views are skipped.
  - While a modal layer is shown (a sheet, an alert), only it is read.
- **Actions:** `App::accessibility_action(id, Activate)` runs the node's tap, or focuses the field.
- **Modifiers:** `.accessibility_label(..)`, `.accessibility_hint(..)`, `.accessibility_value(..)`, `.accessibility_role(..)`, `.accessibility_hidden(..)`, and on the result `.accessibility_checked(..)` and `.accessibility_selected(..)`.
- **Controls describe themselves:**
  - toggles (a switch or a checkbox, on or off);
  - radio rows (checked);
  - tabs (selected);
  - sliders and progress bars (their percentage);
  - bar titles (headings);
  - the Material back arrow ("Back").
- **Android:**
  - `MorphoAccessibility.kt` is an `AccessibilityNodeProvider` for the surface view. Each node is a virtual child (its slot index is the virtual id), with its class name per role, text, state description, hint, heading, checkable or checked, selected, password, and click.
  - Touch exploration goes through `dispatchHoverEvent`, and TalkBack's focus is managed there.
  - Rust tells Kotlin after a frame whose nodes changed, only while a screen reader is on (`nativeAccessibilityEnabled`). JNI protocol 10.
- **iOS:**
  - `MorphoView` is an accessibility container. Its elements are `MorphoElement`s (a `UIAccessibilityElement` subclass) kept by node id, so VoiceOver's focus survives frames, with label, value ("on" or "off" for toggles), hint, traits per role, and their frame.
  - `accessibilityActivate` runs the node's action.
  - A frame whose nodes changed posts a layout change, once VoiceOver has asked for elements.
- **Still to come:**
  - sliders' increment and decrement (swipe up and down);
  - scrolling by three-finger swipe;
  - announcing changes (`announce(..)`);
  - text field editing actions for screen readers;
  - checks with TalkBack and VoiceOver on devices.


## 13. Permissions and notifications (added 2026-12-11)

Two plugin crates, each optional behind a `morpho-ui` feature: an app that uses neither carries none of their code. They show how a plugin reaches the platform without a Morpho release: Kotlin in the Android host, called through `morpho_android::platform`, and the Objective-C runtime on iOS.

**Built:**

- **`morpho-permissions`** (feature `permissions`):
  - `Permission::{Camera, Microphone, Location, Notifications, Photos, Contacts}`;
  - `.status().await` and `.request().await` give a `Status` (`Granted`, `Limited`, `NotDetermined`, `Denied`, `Restricted`; `.allowed()`);
  - `open_settings()` opens the app's page in Settings.
  - Android: `checkSelfPermission` and `requestPermissions`. Location is limited when only the approximate permission is granted. Photos use `READ_MEDIA_IMAGES`, or `READ_EXTERNAL_STORAGE` before Android 13. Android does not tell "not asked" from "denied".
  - iOS: AVFoundation (camera, microphone), Photos (read and write), Contacts, CoreLocation (when in use, through a delegate) and UserNotifications. Each framework is loaded with `dlopen` the first time it is needed, so an app links none of them.
  - The desktop preview grants everything.
- **`morpho-notifications`** (feature `notifications`):
  - `Notification::new(id, title, body).after(delay).schedule()`, `cancel(id)` and `request_permission()`;
  - a notification with the same id replaces the previous one; tapping one opens the app.
  - Android: a `morpho` channel, `AlarmManager.setAndAllowWhileIdle` with `MorphoNotificationReceiver` for later ones (inexact: Android may deliver a few minutes late).
  - iOS: `UNUserNotificationCenter` with a time-interval trigger, and a delegate so notifications also show while the app is open.
- **The platform bridge** (`morpho_android::platform`):
  - `call_static_void` and `call_static_int` call a static Kotlin method through the app's class loader;
  - `on_result` keeps a closure until Kotlin answers with `MorphoPlatform.result(id, code, data)`, through the new native `nativeCallback` (JNI protocol 11; protocol 13 added a text to the answer, for §8).
  - The activity forwards `onRequestPermissionsResult` to `MorphoPermissions`.
- **Declaring them** in the app's `Cargo.toml`, read by `morpho` (`crates/morpho-cli/src/device.rs`):

  ```toml
  [package.metadata.morpho.permissions]
  camera = "Scan receipts with the camera."
  notifications = ""

  [package.metadata.morpho]
  android-permissions = ["android.permission.VIBRATE"]
  ```

  Each permission becomes `<uses-permission>` lines in the Android manifest and, with its sentence, a usage key in the iOS Info.plist (`NSCameraUsageDescription` and the others). A missing sentence or an unknown name stops the build with a message. An app that depends on `morpho-notifications` gets `POST_NOTIFICATIONS` without declaring it. The fast path's manifest declares the receiver; Gradle builds merge it from the library's manifest.
- **The gallery's Device page** asks for each permission and shows, schedules and cancels a notification. CI builds the gallery for Android and iOS and checks its manifest and Info.plist.
- **Still to come:**
  - background location, push notifications, notification actions and badges;
  - telling "not asked" from "denied" on Android (`shouldShowRequestPermissionRationale`);
  - permissions in an app's own Gradle project (its manifest is the app's to edit);
  - checks on devices: the code was built in CI, not yet run on a phone.

## 14. Watch mode: a hot restart (added 2026-12-11)

`--watch` on `morpho preview`, `morpho android run` and `morpho ios run` rebuilds and restarts the app each time a source file is saved.

It is a hot **restart**, not Flutter's hot reload: the app starts again from its first screen and its state is lost. A real hot reload would need to swap code inside a running process and keep the state of every component. Rust has no supported way to do that today, so it stays out of scope for M4.

**Built** (`crates/morpho-cli/src/watch.rs`):

- **What is watched:** the app's folder and every path package. That includes Morpho's crates in the repository, or with `morpho new --morpho-path`.
  - Files counted: `.rs`, `.toml`, images, fonts, `.json`, `.kt`, `.swift`, `.plist`, `.xml`, `.h`.
  - `target`, `build` and hidden folders are skipped.
- **How changes are found:** the files are polled every 300 ms. This works the same on Windows, macOS and Linux and needs no extra crate. After a change, the loop waits until the files stop changing, so saving several files rebuilds once.
- **Desktop:** `morpho preview --watch` stops the window, then runs `cargo run` again.
- **Android:** `morpho android run --watch` runs the normal `run` each time.
  - When only Rust changed, that is the hot-swap: the new library is pushed and the app restarted, without a reinstall.
  - Logcat follows each new process.
- **iOS:** `morpho ios run --watch` builds, reinstalls and relaunches on the simulator.
  - The unified log is streamed by subsystem, so it outlives each relaunch.
- **Errors:** a compile error is printed and the loop waits for the next save.
- **CI:** checks that `preview --watch` in a new app notices a saved file.

**Still to come:**

- keeping the navigation stack across a restart (the route is plain data, so it could be saved and restored);
- file-system events instead of polling, if the poll proves slow on big projects;
- measuring the Android cycle on a device (save to visible change).

## 15. Overscroll: stretch and bounce (accepted 2026-12-11)

**Status: accepted on 2026-12-11 and built the same day (Built, at the end of this section).** Asked for after the `phase/m4` check on the Galaxy A15: does a scroll whose content fits still react when it is pulled?

**What Morpho does today:**

- A scroll stops dead at both edges. `Tree::scroll_by` clamps the offset to `0..=max_scroll` (`tree/mod.rs`), so a drag past an edge moves nothing, and a fling stops when it reaches the end (`App::step_fling`).
- A drag only goes to a scroll that can move (`max_scroll > 0`), so a scroll whose content fits ignores it.
- The one exception is `.refreshable(..)`. At the top, a downward drag pulls at half the finger's speed, even when the content fits (app-basics.md §6). Material slides its indicator over the content; Cupertino moves the content down.
- controls.md promises "Android stretch overscroll, iOS bounce" for `scroll`. Neither exists.

**What the platforms do:**

- **Android 12 and later** replaced the edge glow with a *stretch*.
  - Pulled past an edge, the content stretches along the axis, more slowly than the finger. Released, it relaxes back.
  - A fling that reaches the edge stretches it in proportion to its speed (`EdgeEffect.onAbsorb`), then relaxes.
  - The platform draws the stretch as a warp of the rendered content; the content itself does not move.
  - Classic views overscroll only when their content scrolls (`OVER_SCROLL_IF_CONTENT_SCROLLS`, the default).
- **iOS:** the content itself moves past the edge on a rubber band, following the finger less and less, and springs back on release. A fling runs past the edge, slows quickly and comes back.
  - UIKit's `UIScrollView` bounces only when its content is larger than it, unless `alwaysBounceVertical` is set.
  - SwiftUI's `ScrollView` and `List` bounce vertically even when the content fits. `.scrollBounceBehavior(.basedOnSize)` (iOS 16.4) turns that off.

**The design:**

- **API:** `.overscroll(Overscroll::..)` on `scroll`, `list` and `lazy_vgrid`:
  - `Automatic`, the default: what the platform's own toolkit does (below);
  - `WhenScrollable`: only when the content is longer than the scroll, on that axis;
  - `Always`: also when the content fits;
  - `Never`.
- **`Automatic`:**
  - Material: the stretch, when the content scrolls, on both axes.
  - Cupertino: the bounce. Vertical scrolls bounce even when their content fits, as in SwiftUI; horizontal ones only when it scrolls.
  - Text areas never overscroll: at their end they keep handing the drag to the page (§6, Text areas).
- **Dragging:**
  - The drag goes to the same scroll as today. If no scroll under the finger can move that way, it goes to the innermost one that can overscroll that way: today's fallback, minus the scrolls that cannot overscroll.
  - The part of a drag that the scroll cannot take, past `0` or `max_scroll`, is added to a *pull*: the finger's distance past the edge. What shows depends on the pull:
    - Cupertino: a rubber band, `d × (1 − 1 / (pull × 0.55 / d + 1))`, with `d` the scroll's visible length. This is the curve commonly used to match `UIScrollView`. It follows the finger at about half speed at first and never goes past `d`.
    - Material: a stretch factor, `1 + s(pull / d)`, with `s` rising quickly and then flattening. Its constants are set side by side with Android 16 on the phones.
  - Moving the finger back first undoes the pull, then scrolls. So returning the finger to where the drag started returns the content exactly to the edge, as the refresh pull does today.
  - Lifting the finger while pulled starts a spring back to the edge, with no fling.
  - A finger landing on a scroll that is springing back catches it where it is (the pull is recomputed from what shows). That touch taps nothing, as when it stops a fling.
- **Flings:**
  - A fling that reaches the edge no longer just stops. Its remaining speed starts the same spring from the edge (position 0, that speed).
  - Cupertino: the content goes out past the edge and comes back. Material: the stretch jumps and relaxes.
  - The springs are critically damped: about 0.4 s to settle on Cupertino, and the platform's relax time on Material. Both are tuned against the simulator and the phones.
- **Drawing:**
  - The overscroll is kept apart from the offset. Each scroll node gets an `overscroll` (signed, logical pixels along its axis, below zero past the start) next to `scroll` and `max_scroll`.
    - `scroll_by` stays clamped, so everything that reads the offset is unchanged: lazy stacks build the same rows, and `.scroll_offset(state)` stays within `0..=max`.
    - Setting the offset from a state while overscrolled drops the overscroll.
  - Cupertino: paint moves the scroll's content by the overscroll, inside the scroll's clip. The gap it uncovers shows what is behind the content.
  - Material: paint wraps the content in a layer scaled along the axis only, pivoted on the pulled edge.
    - `DrawCmd::PushLayer`'s `scale` becomes `(x, y)`. Today's callers pass the same value twice, and the Skia backend calls `scale(x, y)`.
    - Android's own stretch is a warp that stretches the content near the edge more. A plain axis scale is the first step. If the side-by-side check shows the difference, a `Stretch` draw command with a Skia runtime shader comes later.
  - While overscrolled, only painting changes: no layout and no component runs, as when scrolling.
- **Pull to refresh:**
  - Material: unchanged. At the top of a refreshable scroll the pull belongs to the refresh: the indicator slides over the content, with no stretch. The bottom edge stretches.
  - Cupertino: the refresh's pull becomes the bounce. The content moves down on the rubber band instead of at half speed, and the indicator shows in the gap. The threshold (64) and the resting place (56) are measured on what shows. This is one mechanism instead of two, as with `UIRefreshControl`.
- **With the rest:**
  - **Sheets:** a sheet's drag keeps precedence. A downward drag on a scroll at its top moves the sheet (and can close it), as today; the scroll's bottom edge overscrolls.
  - **Swipe rows:** unchanged; a horizontal drag on a row is the row's.
  - **Nested scrolls:** a horizontal strip at its end overscrolls itself instead of handing the drag on, on both platforms.
  - **Scroll effects:** `ScrollPhase` gets `overscroll()`, the enclosing scroll's signed overscroll. On Cupertino the positions in the phase include the movement, since the content really moves. This is what the stretching header listed in §5 as still to come needs.
  - **Wheel and trackpad** (the desktop preview): no overscroll; they stay clamped. macOS's elastic trackpad scrolling is after V1.
  - **Reduce motion:** no change, as for flings, which already ignore it. The overscroll follows the finger, and its release is a short spring. To confirm on both platforms.
  - **Screen readers** scroll by actions, which never overscroll.
- **Where it goes:**
  - `tree/mod.rs`: the node's `overscroll`, set without layout. `tree/paint.rs`: the translation or the axis layer.
  - `app/overscroll.rs` (like `refresh.rs` and `swipe.rs`): the pull per look, the drag's leftover, the release and the spring. It is stepped each frame with the fling, and `step_fling` hands its speed over at the edge.
  - `app.rs`: drag targets (`can_scroll` admits scrolls that can overscroll), the release, and catching a spring.
  - `view/scroll.rs` and the lazy containers: `.overscroll(..)`.
  - `display_list.rs` and `morpho-skia`: the axis scale.
  - `app/refresh.rs`: Cupertino's pull on top of the bounce.
  - Docs: controls.md's `scroll` row then matches; app-basics.md §6's refresh paragraph; §5's still-to-come header.
- **Gallery:**
  - The Lists page shows both edges on its long list.
  - A short "Overscroll" section (three rows that fit) with a segmented picker: Automatic, When scrollable, Always, Never.
- **Testing:**
  - Core tests, with the test clock:
    - Cupertino: a drag past the top leaves the offset at 0 and shows the rubber band (less than the finger, never past the visible length). Dragging back undoes it before scrolling. The release returns to 0 within 0.6 s, with no fling.
    - Material: the same drag gives an axis layer pivoted on the top edge, and nothing moves.
    - A fling into the end overscrolls and comes back to 0.
    - Content that fits: Cupertino vertical bounces, Material does not. `Always`, `Never` and `WhenScrollable` on both looks.
    - A text area at its end hands the drag to the page, which overscrolls. A strip at its end overscrolls itself. A sheet still takes a downward drag at its scroll's top.
    - Cupertino refresh: the threshold measured on the bounce. Material refresh unchanged.
    - `.scroll_offset(state)` never leaves `0..=max`; `ScrollPhase::overscroll()`.
  - Phones: the A15 and the Note20 side by side with a native list (Settings) for the stretch's amount and relax time. The iOS simulator side by side with a SwiftUI `List` on the Mac.

**Decisions:** accepted on 2026-12-11, as proposed.

1. **The overscroll kept apart from the offset**, which stays in `0..=max`, so that lazy stacks, `.scroll_offset` and scroll effects keep working unchanged.
2. **Material's stretch as an axis scale first**, with a shader warp only if the side-by-side check calls for it.
3. **`Automatic` as above** (Material: when the content scrolls; Cupertino: vertical always, horizontal when it scrolls). One check on the phones comes first while building: if a short Compose list stretches on Android 16, Material's vertical default becomes "always" too.
4. **Cupertino's pull to refresh built on the bounce:** one mechanism, and the feel of `UIRefreshControl`.
5. **The name `.overscroll(Overscroll::..)`**, its values following SwiftUI's `scrollBounceBehavior`, plus `Never`. The name fits both a stretch and a bounce.
6. **No overscroll for the wheel and the trackpad in M4.**

**Built (M4, 2026-12-11):** as designed, with these details.

- **Where:** each scroll node keeps its `overscroll`, the mode, and the look it was built in. On Cupertino `child_origin` moves the content by the overscroll, so painting and hit testing follow it. On Material, paint wraps the content in a `PushLayer` scaled along the axis and pivoted on the pulled edge, sized so that the viewport's far side moves by the overscroll. `app/overscroll.rs` keeps each scroll's pull and spring.
- **API:** `.overscroll(..)` is on `scroll`, `list` and a refreshable scroll. `lazy_vgrid` and the lazy stacks sit inside a `scroll`, which takes it. `ScrollPhase` has an `overscroll` field rather than a method, as its other values are fields.
- **Drag targets,** in order: the innermost scroll that can still move that way, then the innermost that can be pulled past its edge that way, then today's fallback (so a drag still cancels a tap).
- **Springs:**
  - Cupertino: the rubber band's 0.55, and a critically damped spring at 14 rad/s on what shows, back within 0.4 s. A fling hands over its speed as it is.
  - Material: Android's `EdgeEffect` values. The stretch curve is `dampStretchVector`, and a pull's stretch is that share of the viewport. The spring runs at 24.657 rad/s on the pull, and a fling's speed counts 13 times.
  - A fling hands over at the moment it reached the edge, worked out from its decay, so a slow frame does not change the motion.
  - The release springs every held pull back, whatever the touch became (a sheet drag or a row swipe too).
- **Decision 3's check:** no phone check was needed. Compose's maintainers say that a `LazyColumn` whose items fit is not scrollable, so it has no overscroll ([Kotlin Slack](https://slack-chats.kotlinlang.org/t/27117817/hi-is-lazycolumn-supposed-to-not-have-an-overscroll-effect?t=v2)). Material's `Automatic` stays "when the content scrolls".
- **On the Galaxy A15 (Android 16):** the gallery's home page stretches when pulled down at its top (the bottom edge was only checked by the tests), and springs back.
  - Settings' About phone, pulled past its end by the same 1,100 px finger movement, moves its far edge about 50 device pixels; the home page pulled at its top moves its far edge about 48.
  - Android's warp stretches about 3.3 % next to the pulled edge and 1.25 % at the far one; Morpho's scale is a uniform 2.3 %. The amount matches and the shape differs (decision 2: a shader warp only if wanted).
  - One UI's pages with a large title grow the title when pulled at the top instead of stretching.
  - The Lists page's three fitting rows stretch from their top with `Always` and stay put with `Automatic`. Material's pull to refresh keeps the top of the long list.
- **Tests:** nine core tests (`app/overscroll_tests.rs`) and a Skia one (a layer scaled on one axis).
- **Not done:** the iOS simulator beside a SwiftUI `List` (needs the Mac), the Note20, the relax time measured on a phone (a screenshot takes 4.5 s on the A15), Material's warp, and a ready-made stretching header.
