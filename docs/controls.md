# Morpho control catalogue — V1

Status: **Living catalogue**, updated 2026-12-11 at the end of M4 (first draft 2026-12-02) · Companion to [dsl.md](dsl.md) (API style), [architecture.md](https://github.com/Eel2000/Morpho/blob/staging/docs/architecture.md) (handlers §6, layout §7, theming §12), [text-ime.md](https://github.com/Eel2000/Morpho/blob/staging/docs/text-ime.md) (text fields), [app-basics.md](https://github.com/Eel2000/Morpho/blob/staging/docs/app-basics.md) (M3) and [polish.md](https://github.com/Eel2000/Morpho/blob/staging/docs/polish.md) (M4).

This is the list of controls and control-level modifiers Morpho V1 ships, what each looks like on Android (Material 3) and iOS (Cupertino), and which native control would replace it when native handlers arrive. The native column keeps the handler seam honest: every V1 control must have a sensible native counterpart, or be explicitly Skia-only.

**Legend:** ✅ built · ◐ partly built (what is missing is said) · ○ planned, not built yet. Signatures are the ones in the code (`morpho_core::view`, `morpho_core::prelude`).

---

## 1. Principles

- **Behaviour and style are separate.** A control's behaviour (state, gestures, keyboard, accessibility) is written once in core. Its look comes from the theme's look: Material on Android, Cupertino on iOS (architecture.md §12, polish.md §2).
- **Two levels of platform look in V1:**
  - **Full platform look** for the controls people touch most, where "almost native" is noticed: `button`, `text_field` / `secure_field`, `toggle`, the navigation bar, the tab bar, `sheet`, `alert`. ✅ in M4, except large titles (§6).
  - **Shared look with platform accents** for the rest: one design, with platform colours, fonts, corner radii and touch feedback.
- **Automatic platform behaviour,** with no code from the app:
  - ✅ minimum touch target of 48 dp on Android and 44 pt on iOS (the visual can be smaller; the hit area grows);
  - ✅ text follows the system font size (Android font scale, iOS Dynamic Type, capped at 2×);
  - ✅ dark mode and reduced motion follow the system; ○ right-to-left layout.
- ✅ **Every control describes itself to screen readers** (TalkBack, VoiceOver): role, label, value, state (§9).
- **Common modifiers work on every control** (§8): layout, drawing, press, motion and accessibility.

## 2. Layout and containers

| Control | Signature | Notes | Status | Native later (Android / iOS) |
|---|---|---|---|---|
| `vstack`, `hstack`, `zstack` | `vstack((a, b, ..)).spacing(8.0)` | Compose `Column` / `Row` / `Box` rules (architecture.md §7); `.alignment(..)` | ✅ | Stay Morpho layout; children may be native |
| `spacer` | `spacer()` | Weighted empty child | ✅ | — |
| `flow` | `flow((..))` | Wraps children onto new lines (chips) | ✅ | — |
| `scroll` | `scroll(content).axis(Axis::Horizontal)` | Flings; `.scroll_offset(state)` reads the offset; `.refreshable(..)`; scroll effects (§7). Past an edge it stretches (Material) or bounces (Cupertino), `.overscroll(Overscroll::Automatic \| WhenScrollable \| Always \| Never)` (polish.md §15). Scroll indicators: ○ | ◐ | `ScrollView` / `UIScrollView` |
| `list` | `list(items, key, row)` | Lazy and keyed; `.swipe_actions(..)`, `.refreshable(..)`, `.separators(..)`, `.overscroll(..)` | ✅ | `RecyclerView` / `UICollectionView` |
| `lazy_vstack`, `lazy_hstack` | `lazy_vstack(items, key, row)` | Lazy stacks; only what is near the screen is built | ✅ | same |
| `lazy_vgrid` | `lazy_vgrid(items, key, cell).columns(Columns::Adaptive(120.0))` | Lazy grid; `.spacing(..)`, `.spacing_xy(..)` | ✅ | `RecyclerView` + `GridLayoutManager` / `UICollectionView` |
| `for_each` | `for_each(items, key, view)` | Eager; for short collections inside stacks | ✅ | — |
| `layout` | `layout(children, policy)` | Custom layout with a `LayoutPolicy` (dsl.md §6) | ✅ | — |
| `divider` | `divider()` | Hairline | ○ | — (drawn) |
| `canvas` | `canvas(\|ctx, size\| ..)` | Custom drawing: paths, gradients, text, images | ○ | Skia-only; hosted in a native view later |

**Pull to refresh:** `.refreshable(async move { .. })` on `scroll` and `list`. The spinner shows until the future completes: Material's circular indicator sliding from the top, the iOS activity indicator under the content. ✅

## 3. Display

| Control | Signature | Material | Cupertino | Status | Native later |
|---|---|---|---|---|---|
| `text` | `text("Hi")`, `text(rx!("{n} items"))` | Roboto, Material 3 type scale | San Francisco, iOS text styles | ✅ | `TextView` / `UILabel` |
| `image` | `image(ImageData::png(BYTES)?)`, `image(Image::url(..))` | — | — | ◐ | `ImageView` / `UIImageView` |
| `icon` | `icon(Icon::Home).icon_size(24.0).color(..)` | Material Symbols | Material Symbols (SF Symbols ○) | ✅ | `ImageView` / `UIImageView` |
| `progress` | `progress()` (spinner), `progress_value(state)` (0.0–1.0, linear) | Circular / linear indicators | Activity indicator / thin bar | ✅ | `ProgressBar` / `UIActivityIndicatorView`, `UIProgressView` |
| `label` | `label("Settings", Icon::Settings)` | Icon + text | Icon + text | ✅ | — (composition) |

**Text modifiers** ✅: `.font(Font::Title)`, with the roles `LargeTitle`, `Title`, `Title2`, `Title3`, `Headline`, `Body`, `Callout`, `Subheadline`, `Footnote`, `Caption`, `Caption2` (each maps to the Material 3 and iOS sizes); `.font_size(17.0)`, `.font_weight(FontWeight::SEMIBOLD)`, `.bold()`, `.italic()`, `.font_family("Inter")`, `.color(..)`, `.line_limit(2)`, `.text_align(TextAlign::Center)`. ○ `.truncation(..)`, `.line_height(..)`, selectable text.

**Fonts** ✅: families bundled with the app, `app(root).font(FontFamily::new("Inter").regular(..).bold(..))`, and a theme default with `Theme::font_family(..)`. System fonts otherwise.

**Images:**
- ✅ PNG and JPEG from bytes (`ImageData::png`, `::jpeg`, `::decode`), and `Image::url(..)` through `morpho-http`, decoded off the UI thread and cached.
- ○ `Image::asset(..)` and `Image::file(..)` sources, `.placeholder(..)` and `.on_error(..)`, `.content_mode(..)`, WebP, GIF, SVG images.

**Icons** ✅:
- `Icon` has about 50 Material Symbols (`Home`, `Search`, `Settings`, `Person`, `Add`, `Close`, `Check`, `ArrowBack`, ...), drawn from their vector paths on both platforms (Apache 2.0).
- Line glyphs: `Icon::Glyph(Glyph::CHECK)`.
- Custom: `Icon::path(svg_path, width, height)`.
- ○ SF Symbols on iOS (Apple's licence allows them on Apple platforms only).

## 4. Buttons and selection

### `button` ✅

```rust
button("Save", save)
button("Delete", delete).role(Role::Destructive)
button("Continue", next).button_style(ButtonStyle::Filled).button_size(ButtonSize::Large).fill_max_width()
button("Send", send).disabled(draft.with(|d| d.is_empty()))
```

| `ButtonStyle` | Material 3 | Cupertino |
|---|---|---|
| `Filled` (default) | Filled button | `.borderedProminent`, with a soft shadow |
| `Tonal` | Filled tonal button | `.bordered` |
| `Elevated` | Elevated button (level 1, rising while pressed) | Light button with a soft shadow |
| `Outlined` | Outlined button | Thin outline |
| `Text` | Text button | Plain tinted text (`.borderless`) |
| `Plain` | The label alone, ripple only | The label alone, highlight only |

- `.button_size(ButtonSize::Small | Regular | Large)`, `.disabled(..)` (38% opacity on Material, the secondary colour on iOS).
- `.role(Role::Destructive)` uses the error colour on Android and red on iOS; `Role::Cancel` is used by alerts and sheets.
- **Press feedback** ✅: the Material ripple, or the iOS dim and spring-back, by look. `.press_effect(..)` changes it (§8).
- Elevation is built in; `.elevation(dp)` changes it.
- Per-button colours: `.background(..)`, `.color(..)`, `.corner_radius(..)`.
- ○ Icon-only buttons (`button(Icon::Add, ..)`), and custom styles through a `ButtonStyle` trait as in SwiftUI. `ButtonStyle` is an enum today.

| Native later | `MaterialButton` / `UIButton` (configuration API) |
|---|---|

### `toggle` ✅

```rust
toggle("Dark mode", dark)
toggle("Accept terms", accepted).toggle_style(ToggleStyle::Checkbox)
```

| Style | Material | Cupertino | Native later |
|---|---|---|---|
| `Switch` (default) | Material 3 switch: the thumb slides and grows on a spring | iOS switch | `MaterialSwitch` / `UISwitch` |
| `Checkbox` | Material checkbox, the mark grows in | Circle with a checkmark (Reminders style; iOS has no checkbox) | `MaterialCheckBox` / — (drawn) |

### `radio_group` ✅

```rust
radio_group(size, [("Small", Size::S), ("Medium", Size::M), ("Large", Size::L)])
```

Material radio buttons on Android; on iOS a list with a checkmark on the selected row. Native later: `RadioGroup` / — (drawn).

### `picker` ✅

```rust
picker(sort, [("Newest", Sort::New), ("Popular", Sort::Top)]).picker_style(PickerStyle::Segmented)
picker(country, countries)                                     // PickerStyle::Menu
```

| Style | Material | Cupertino | Native later |
|---|---|---|---|
| `Menu` (default) | Exposed dropdown menu | Pop-up button with a menu | `Spinner` / `UIButton` with `UIMenu` |
| `Segmented` | Segmented button | Segmented control, the pill sliding on a spring | `MaterialButtonToggleGroup` / `UISegmentedControl` |

The wheel style is post-V1 (§11).

### `date_picker` and `time_picker` ○

Planned for M4 and **not built yet**:

```rust
date_picker("Birthday", birthday).range(min_date..=today)
time_picker("Reminder", reminder_time).minute_interval(5)
```

| Style | Material 3 | Cupertino | Native later |
|---|---|---|---|
| `Compact` | A field opening the modal date picker | A rounded button opening the calendar popover | `MaterialDatePicker` / `UIDatePicker` (`.compact`) |
| `Graphical` | Docked calendar | Inline calendar | `CalendarView` / `UIDatePicker` (`.inline`) |
| Time | Clock dial dialog | Wheel popover | `MaterialTimePicker` / `UIDatePicker` (`.time`) |

### `slider` ✅

```rust
slider(volume, 0.0..=1.0).step(0.1).on_editing_changed(|editing| ..)
```

Material 3 slider / iOS slider. Native later: `Slider` (Material) / `UISlider`.

### File and folder pickers ○

Planned for M4 and **not built yet**: the system's pickers (Android's document picker, `UIDocumentPickerViewController`), with filters by type or extension.

## 5. Text input

Full design in [text-ime.md](https://github.com/Eel2000/Morpho/blob/staging/docs/text-ime.md).

| Control | Signature | Notes | Status | Native later |
|---|---|---|---|---|
| `text_field` | `text_field(state)` | The platform keyboard with composition (IME), selection handles, the magnifier, the edit menu | ✅ | `TextInputEditText` / `UITextField` |
| text area | `text_field(state).multiline(3).max_lines(8)` | Grows from 3 to 8 lines, then scrolls its text inside; a drag at its end goes on to the page | ✅ | `UITextView` |
| `secure_field` | `secure_field(state)` | Masked; no cut or copy. ○ `.reveal_toggle(..)` | ◐ | same, secure mode |
| `search_field` | `search_field(query)` | Search icon, clear button | ○ | `SearchView` / `UISearchTextField` |

**Text field modifiers** ✅:
- what it shows: `.placeholder(..)`, `.label(..)`, `.supporting_text(..)`, `.error(..)`;
- the keyboard: `.keyboard(Keyboard::Email)`, `.submit_label(Submit::Next)`, `.on_submit(..)`, `.autocorrect(false)`, `.capitalization(..)`;
- the text: `.max_length(..)`, `.filter(..)`, `.font_size(..)`, `.color(..)`;
- its style: `.text_field_style(..)`.

○ `.focused(state)`, `.content_type(..)` (autofill).

| `TextFieldStyle` | Material 3 | Cupertino |
|---|---|---|
| `Outlined` (default) | Outlined field | Rounded border field |
| `Filled` | Filled field, a line under it | Grey rounded field |
| `Plain` | No decoration | No decoration |

- `.label("Email")` floats on Material: it sits in the field when it is empty, and rises onto the outline when the field is focused or filled. On iOS it is a label above the field.
- `.supporting_text(..)` shows help text under the field.
- `.error(..)` turns the field red and shows its message instead of the help text.

## 6. Navigation and presentation

### `navigation_stack` ✅

```rust
navigation_stack(home())
    .destination(|route: Route| match route {
        Route::Detail(id) => detail(id).any(),
        Route::Settings   => settings().any(),
    })

// inside a screen
view.navigation_title("Inbox")
    .toolbar([button("Edit", edit)])
let nav = use_navigator::<Route>();
nav.push(Route::Detail(id));
nav.pop();
```

| | Material 3 | Cupertino |
|---|---|---|
| Bar | Top app bar, back arrow | Navigation bar, chevron back |
| Push transition | Shared axis | Slide from the right |
| Back | System back gesture and button (hosts.md §7) | Edge swipe and back button |
| Native later | `MaterialToolbar` + fragments / `UINavigationController` | |

- Typed routes. The stack is also a state, `navigation_stack(home()).path(path_state)`, so apps can push, pop or reset it from code and deep links (app-basics.md §3).
- `Navigator`: `push`, `pop`, `pop_to_root`, `set_path`, `depth`.
- `.navigation_bar_hidden(true)` hides the bar.
- ○ Large titles (`TitleMode::Large`), icons and leading items in the bar.

### `tab_view` ✅

```rust
tab_view((
    tab("Home", Icon::Home, home()),
    tab("Search", Icon::Search, search()),
    tab("Profile", Icon::Person, profile()).badge(move || unread.get()),
))
.selection(current_tab)
```

Material navigation bar (the pill on the selected tab grows in on a spring) / iOS tab bar. Each tab keeps its own screen, scroll position and state. Native later: `BottomNavigationView` / `UITabBarController`.

### `sheet` ✅

```rust
view.sheet(show_filters, || filters())
    .detents(&[Detent::Medium, Detent::Large])
    .interactive_dismiss(true)
view.sheet_item(selected, |item| details(item))
view.full_screen_cover(show, || onboarding())
```

Material modal bottom sheet / iOS sheet with detents and a grabber. Drag to resize or dismiss. Native later: `BottomSheetDialogFragment` / `UISheetPresentationController`.

### `alert` and `confirmation_dialog` ✅

```rust
view.alert(show_delete, "Delete message?", (
    button("Delete", delete).role(Role::Destructive),
    button("Cancel", || {}).role(Role::Cancel),
))
.message("This cannot be undone.")

view.confirmation_dialog(show_share, "Share", (..))
```

| | Material 3 | Cupertino | Native later |
|---|---|---|---|
| `alert` | Dialog | Alert | `MaterialAlertDialogBuilder` / `UIAlertController(.alert)` |
| `confirmation_dialog` | Bottom sheet with actions | Action sheet | `BottomSheetDialog` / `UIAlertController(.actionSheet)` |

### `menu` ✅

```rust
menu(Icon::MoreVert, (
    button("Edit", edit),
    button("Delete", delete).role(Role::Destructive),
))
```

Material dropdown menu / iOS pull-down menu (rows turn grey while pressed). Native later: `PopupMenu` / `UIMenu`. Long-press context menus on any view are post-V1.

## 7. Motion ✅

Built in M4 (polish.md §5).

- **Animating a value:** `animate(target, Animation::spring())` in a component. It returns the value of the current frame, for numbers, colours, sizes and offsets (`Animatable`).
- **The `Animation` kinds:**
  - `tween(seconds)` with a `.curve(..)`;
  - `spring()` with `.stiffness(..)` and `.damping(..)`;
  - Material 3 Expressive springs: `spatial(MotionSpeed)` and `effects(MotionSpeed)`;
  - modifiers on any of them: `.delay(..)`, `.repeat(..)`, `.autoreverse()`.
- **Controllers:** `animation_controller(initial)` drives a value from events: `animate_to`, `animate_to_with_velocity` (after a fling), `snap_to`, `stop`.
- **Appearing and disappearing:** `.transition(Transition::fade().and(Transition::slide(Edge::Bottom)))`, on a view that comes and goes. The transitions are `fade`, `scale(from)`, `slide(edge)` and `offset(x, y)`.
- **Reduced motion:** when the system asks for it (`reduce_motion()`), animations jump to their end.
- **Scroll effects:**
  - `.parallax(speed)` moves a view at a fraction of the scroll;
  - `.scroll_effect(|phase, effect| ..)` sets opacity, scale, rotation and offset from where the view is in the viewport (`ScrollPhase`).
- **Built into the controls:** switches, checkboxes, the segmented pill, the floating label, press feedback, sheets, and navigation transitions.

## 8. Common modifiers

| Kind | Modifiers | Status |
|---|---|---|
| Layout | `.padding(..)`, `.padding_insets(..)`, `.size(..)`, `.width(..)`, `.height(..)`, `.fill_max_width()`, `.fill_max_height()`, `.fill_max_size()`, `.weight(..)`, `.align(..)`, `.offset(..)`, `.ignores_safe_area()` | ✅ |
| Drawing | `.background(..)`, `.border(..)`, `.corner_radius(..)`, `.opacity(..)`, `.scale(..)`, `.rotation(..)` | ✅ |
| Elevation | `.elevation(dp)` (Material 3's two shadows per level), `.shadow(Shadow::new(color).offset(..).blur(..).spread(..))` | ✅ |
| Input | `.clickable(..)`, `.press_effect(..)` on buttons, `.press_target()` to put the press effect on part of a view | ✅ |
| Press effects | `PressEffect::ripple()`, `unbounded_ripple()`, `ripple_color(..)`, `highlight(..)`, `dim(..)`, `scale(..)`, `morph(..)` (Material 3 Expressive pressed shape), `lift(..)`, `none()`, combined with `.and(..)` | ✅ |
| Async | `.task(async { .. })`, `.task_id(id, async { .. })` | ✅ |
| Environment | `.theme(..)`, `.provide(..)` | ✅ |
| Accessibility | `.accessibility_label(..)`, `.accessibility_hint(..)`, `.accessibility_value(..)`, `.accessibility_role(..)`, `.accessibility_hidden(..)`; on the result, `.accessibility_checked(..)` and `.accessibility_selected(..)` | ✅ |
| Others | `.disabled(..)` on any view, `.tint(..)`, `.hidden(..)` | ○ (`disabled` exists on buttons) |

## 9. Accessibility ✅

Built in M4 (polish.md §12).

- **The semantics.** Every control reports a role to TalkBack and VoiceOver: text, header, button, link, image, text field, switch, checkbox, radio button, slider, tab or progress bar. It also reports its label, value, hint and state (checked, selected, focused, secure).
- **Tappable views** are read as one element, labelled with the text inside them.
- **Modals.** While a sheet or an alert is shown, only it is read.
- **Controls describe themselves:**
  - toggles say on or off;
  - radio rows and tabs say whether they are selected;
  - sliders and progress bars give their percentage;
  - bar titles are headers;
  - the back arrow is "Back".
- A double tap runs the element's action, or focuses the field.
- ○ Slider increments by swipe, scrolling by three-finger swipe, `announce(..)`, checks with TalkBack and VoiceOver on devices.

## 10. Theming and previews

```rust
app(root)
    .theme(Theme::platform()                      // Material on Android, Cupertino on iOS
        .accent(Color::hex(0x6750A4))
        .dynamic_color(true)                      // Android 12+: colours from the wallpaper
        .font_family("Inter"))
    .font(FontFamily::new("Inter").regular(INTER).bold(INTER_BOLD))
```

- **Choosing the look.** `Theme::material()` or `Theme::cupertino()` forces one look on both platforms. `.appearance(Appearance::Dark)` forces light or dark.
- **Colour roles** ✅. `colors()` gives the Material 3 roles (`primary`, `on_primary`, `surface`, `surface_container_*`, `outline`, `error`, ...) in both looks. On iOS each role holds the iOS system colour that plays it.
- **Previews** ✅. `#[preview]` shows a component in VS Code: one panel per component, devices, light and dark, Material and Cupertino side by side (preview.md).
- ○ `.corner_scale(..)`, and styling a whole subtree with one style (`.environment_button_style(..)`).

## 11. Milestones

| Milestone | Controls | Status |
|---|---|---|
| **M1** Core | `vstack`, `hstack`, `zstack`, `spacer`, `text`, `image`, `button`, `scroll`, `layout` | ✅ (`divider` and `canvas` ○) |
| **M2** Text | `text_field`, `secure_field` | ✅ (`search_field` and selectable `text` ○) |
| **M3** App basics | `list` (swipe actions, refresh), `lazy_vgrid`, lazy stacks, `for_each`, `flow`, `navigation_stack`, `tab_view`, `sheet`, `alert`, `confirmation_dialog`, `menu`, `toggle`, `radio_group`, `picker`, `slider`, `progress`, `label`, `image` (URL) | ✅ |
| **M4** Polish | Material and Cupertino styles for the controls of §1; `ButtonStyle`, `TextFieldStyle`, sizes and disabled; press effects, elevation and shadows; text areas; the theme, colour roles, dark mode and dynamic colour; fonts; icons; the animation API, transitions and scroll effects; accessibility; `#[preview]` | ✅ |
| **M4** Polish, not yet built | `date_picker`, `time_picker`; file and folder pickers; large titles; SF Symbols; a `ButtonStyle` trait for custom styles | ○ |

## 12. After V1

Wheel picker style · stepper · long-press context menus · `form` / `section` grouped settings style · snackbar / toast · horizontal pager and carousel · `searchable` navigation-bar search · drag and drop · web view, map and video player (platform views, M5) · rich-text editor · charts library (paid add-on candidate).

## 13. Decisions

Settled on 2026-12-02, updated 2026-12-11.

| Question | Decision |
|---|---|
| Checkbox on iOS | **Reminders-style circle** with a checkmark (§4) |
| Horizontal pager / carousel | **After V1.** Until then, a horizontal `scroll` or `lazy_hstack` covers simple carousels |
| Date and time pickers | Planned in M3, then moved to **M4**; still to build |
| `weight` naming | **`.weight(..)` is the layout weight** (Compose's `Modifier.weight`); **`.font_weight(..)`** sets the font weight on text |
| Default text field style | **`Outlined`** on both looks (the draft had `Filled` on Android) |
| Icons | **Material Symbols on both platforms** for now; SF Symbols on iOS later |
| Custom button styles | **An enum of six styles in M4**; a `ButtonStyle` trait later, if apps need more than the styles plus colours, sizes and press effects |
