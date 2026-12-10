# Morpho control catalogue — V1

Status: **Draft for review** · Date: 2026-12-02 · Companion to [dsl.md](dsl.md) (API style), [architecture.md](architecture.md) (handlers §6, layout §7, theming §12) and [text-ime.md](text-ime.md) (text fields).

This is the list of controls and control-level modifiers Morpho V1 ships, what each looks like on Android (Material 3) and iOS (Cupertino), and which native control would replace it when native handlers arrive. The native column is there to keep the handler seam honest: every V1 control must have a sensible native counterpart, or be explicitly Skia-only.

---

## 1. Principles

- **Behaviour and style are separate.** A control's behaviour (state, gestures, keyboard, accessibility) is written once in core. Its look comes from a style chosen by the theme: Material on Android, Cupertino on iOS (architecture.md §12).
- **Two levels of platform look in V1:**
  - **Full platform look** for the controls people touch most, where "almost native" is noticed: `button`, `text_field` / `secure_field`, `toggle`, the navigation bar, the tab bar, `sheet`, `alert`.
  - **Shared look with platform accents** for the rest: one design, with platform colours, fonts, corner radii and touch feedback (ripple on Android, highlight on iOS).
- **Automatic platform behaviour,** with no code from the app:
  - minimum touch target of 48 dp on Android and 44 pt on iOS (the visual can be smaller; the hit area grows);
  - text follows the system font size setting (Android font scale, iOS Dynamic Type);
  - dark mode, right-to-left layout and reduced motion follow the system.
- **Every control carries an accessibility role** from V1, even though the accessibility tree ships later (architecture.md §14).
- **Common modifiers work on every control:** `.disabled(..)`, `.tint(..)`, `.hidden(..)`, `.opacity(..)`, `.accessibility_label(..)`, plus all layout, draw and input modifiers (dsl.md §6–7, architecture.md §7).

## 2. Layout and containers

| Control | Signature | Notes | Native later (Android / iOS) |
|---|---|---|---|
| `vstack`, `hstack`, `zstack` | `vstack((a, b, ..))` | Compose `Column` / `Row` / `Box` rules (architecture.md §7) | Stay Morpho layout; children may be native |
| `spacer` | `spacer()` | Weighted empty child | — |
| `divider` | `divider()` | Hairline, 1 physical pixel; horizontal in `vstack`, vertical in `hstack` | — (drawn) |
| `scroll` | `scroll(content).axis(Axis::Vertical)` | Platform physics: Android stretch overscroll, iOS bounce; scroll indicators; `.scroll_position(state)` to read or set the offset | `ScrollView` / `UIScrollView` |
| `list` | `list(items, key, row)` | Lazy, keyed, prefetching (architecture.md §11); `.swipe_actions(..)` on rows; `.refreshable(..)` | `RecyclerView` / `UICollectionView` |
| `lazy_vgrid` | `lazy_vgrid(items, key, cell).columns(Columns::Fixed(3) \| Columns::Adaptive(120))` | Lazy grid for photos and cards; reuses `list` machinery | `RecyclerView` + `GridLayoutManager` / `UICollectionView` |
| `for_each` | `for_each(items, key, view)` | Eager; for short collections inside stacks | — |
| `layout` | `layout(children, \|measurables, constraints\| ..)` | Custom layout (dsl.md §6) | — |
| `canvas` | `canvas(\|ctx, size\| { ctx.draw_path(..) })` | Custom drawing with a Skia-like API: paths, gradients, text, images. For charts, gauges, signatures | Skia-only; hosted in a native view later |

**Pull to refresh:** `.refreshable(async move { .. })` on `scroll`, `list` and `lazy_vgrid`. The spinner shows until the future completes. Material: circular indicator sliding from the top. Cupertino: activity indicator revealed under the bounce.

## 3. Display

| Control | Signature | Material | Cupertino | Native later |
|---|---|---|---|---|
| `text` | `text("Hi")`, `text(state)`, `text(rx!(..))`, `text(spans)` | Roboto, Material type scale | San Francisco, iOS text styles | `TextView` / `UILabel` |
| `image` | `image(Image::asset("logo.png"))`, `image(Image::url(..))`, `image(Image::file(..))`, `image(Icon::Home)` | — | — | `ImageView` / `UIImageView` |
| `progress` | `progress()` (spinner), `progress_value(state)` (0.0–1.0, linear) | Circular / linear Material indicators | `UIActivityIndicatorView`-style spinner / thin progress bar | `ProgressBar` / `UIActivityIndicatorView`, `UIProgressView` |
| `label` | `label("Settings", Icon::Gear)` | Icon + text, 8 dp gap | Icon + text, SF-style alignment | — (composition) |

**Text modifiers:** `.font(Font::Title)`, `.font_weight(FontWeight::Bold)` (named so it doesn't clash with the layout `.weight(..)`; §10), `.italic()`, `.foreground(Color::SECONDARY)`, `.line_limit(2)`, `.truncation(Truncation::Tail)`, `.text_align(TextAlign::Center)`, `.line_height(1.4)`, `.selectable(true)` (long-press to select and copy).

**Images:**
- `Image::url(..)` loads through `morpho-http` when present, decodes on the worker pool at display size, caches in memory (architecture.md §13). `.placeholder(view)` and `.on_error(view)` while loading or on failure.
- `.content_mode(ContentMode::Fit | Fill)`, `.clip_shape(Shape::Circle)`, `.tint(..)` for template images.
- Formats in V1: PNG, JPEG, WebP, GIF (first frame), SVG for icons only.

**Icons:**
- `Icon` is a semantic set of about 80 common icons (`Home`, `Search`, `Settings`, `Plus`, `Trash`, `Share`, `ChevronRight`, `Close`, `Check`, `Heart`, ...).
- Android draws them from a bundled subset of Material Symbols (Apache 2.0).
- iOS draws the matching SF Symbol, rasterised through UIKit at the needed size and cached. SF Symbols are only used on Apple platforms, as Apple's licence requires; desktop previews use the Material set.
- Custom icons: `Icon::svg(include_bytes!(..))`.

## 4. Buttons and selection

### `button`

```rust
button("Save", save)
button(Icon::Plus, add)                            // icon-only: needs .accessibility_label(..)
button(label("Delete", Icon::Trash), delete).role(Role::Destructive)
button("Continue", next).button_style(ButtonStyle::Filled).fill_max_width()
```

| `ButtonStyle` | Material 3 | Cupertino |
|---|---|---|
| `Filled` (default for primary actions) | Filled button | `.borderedProminent` |
| `Tonal` | Filled tonal button | `.bordered` |
| `Outlined` | Outlined button | `.bordered` |
| `Text` (default) | Text button | Plain tinted text (`.borderless`) |
| `Plain` | No decoration, ripple only | No decoration, highlight only |
| Custom | `impl ButtonStyle` (below) | same |

- `.role(Role::Destructive)` uses the error colour on Android and red on iOS; `Role::Cancel` is used by alerts and sheets.
- `.button_size(ButtonSize::Small | Medium | Large)`.
- Pressed feedback: ripple (Android), dim and spring-back (iOS). Built so far: the Material ripple on buttons and `.clickable` views, on both platforms until Cupertino styling lands. Disabled: 38% opacity (Material) / secondary colour (Cupertino).

**Custom styles**, like SwiftUI's `ButtonStyle`:

```rust
struct Pill;
impl ButtonStyle for Pill {
    fn body(&self, b: ButtonConfig) -> impl View {
        b.label
            .padding((8, 16))
            .background(if b.pressed { Color::ACCENT.darker() } else { Color::ACCENT })
            .corner_radius(999)
    }
}

button("Follow", follow).button_style(Pill)
```

| Native later | `MaterialButton` / `UIButton` (configuration API) |
|---|---|

### `toggle`

```rust
toggle("Dark mode", dark)
toggle("Accept terms", accepted).toggle_style(ToggleStyle::Checkbox)
```

| Style | Material | Cupertino | Native later |
|---|---|---|---|
| `Switch` (default) | Material 3 switch | iOS switch | `MaterialSwitch` / `UISwitch` |
| `Checkbox` | Material checkbox | Circle with checkmark (iOS has no checkbox; this is the Reminders-style control) | `MaterialCheckBox` / — (drawn) |

### `radio_group`

```rust
radio_group(size, [("Small", Size::S), ("Medium", Size::M), ("Large", Size::L)])
```

Material radio buttons on Android; on iOS a list with a checkmark on the selected row (the iOS convention). Native later: `RadioGroup` / — (drawn).

### `picker`

```rust
picker(sort, [("Newest", Sort::New), ("Popular", Sort::Top)]).picker_style(PickerStyle::Segmented)
picker(country, countries).picker_style(PickerStyle::Menu)
```

| Style | Material | Cupertino | Native later |
|---|---|---|---|
| `Segmented` | Segmented button | Segmented control | `MaterialButtonToggleGroup` / `UISegmentedControl` |
| `Menu` (default) | Exposed dropdown menu | Pop-up button with menu | `Spinner` / `UIButton` with `UIMenu` |

The wheel style is post-V1 (§9). Date and time pickers are below.

### `date_picker` and `time_picker`

```rust
date_picker("Birthday", birthday)                          // State<NaiveDate>
    .range(min_date..=today)
    .date_picker_style(DatePickerStyle::Compact)

time_picker("Reminder", reminder_time)                     // State<NaiveTime>
    .minute_interval(5)

date_picker("Departure", depart).with_time()               // date and time: State<NaiveDateTime>
```

| Style | Material 3 | Cupertino | Native later |
|---|---|---|---|
| `Compact` (default) | A field showing the date; tapping opens the modal date picker dialog (calendar, with a switch to text input) | A small rounded button showing the date; tapping opens the calendar popover | `MaterialDatePicker` / `UIDatePicker` (`.compact`) |
| `Graphical` | Docked calendar shown inline | Inline calendar (`.inline`) | `CalendarView` / `UIDatePicker` (`.inline`) |
| Time | Time picker dialog with a clock dial (switchable to keyboard input) | Compact time button opening the wheel popover | `MaterialTimePicker` / `UIDatePicker` (`.time`) |

- Dates use the `chrono` types; the first day of the week, month names, 12/24-hour clock and number formats follow the device locale.
- `.range(..)` limits selectable dates; `.minute_interval(..)` limits minutes.
- Accessibility role: adjustable value; each calendar day is a button.

### `slider`

```rust
slider(volume, 0.0..=1.0).step(0.1).on_editing_changed(|editing| ..)
```

Material 3 slider / iOS slider. Native later: `Slider` (Material) / `UISlider`.

## 5. Text input

Full design in [text-ime.md](text-ime.md).

| Control | Signature | Notes | Native later |
|---|---|---|---|
| `text_field` | `text_field(state)` or `text_field(text_field_state())` | Single line by default; `.multiline(1..=5)` grows from 1 to 5 lines, then scrolls | `TextInputEditText` / `UITextField`, `UITextView` |
| `secure_field` | `secure_field(state)` | Masked; no cut or copy; `.reveal_toggle(true)` shows an eye button | same, secure mode |
| `search_field` | `search_field(query).on_submit(search)` | Leading search icon, clear button, `Submit::Search` | `SearchView` / `UISearchTextField` |

**Text field modifiers:** `.placeholder(..)`, `.keyboard(Keyboard::Email)`, `.submit_label(Submit::Next)`, `.on_submit(..)`, `.content_type(ContentType::Email)`, `.autocorrect(false)`, `.capitalization(..)`, `.max_length(..)`, `.filter(..)`, `.focused(state)`, `.text_field_style(..)`.

| `TextFieldStyle` | Material 3 | Cupertino |
|---|---|---|
| `Filled` (Android default) | Filled text field with floating label | Grey rounded field |
| `Outlined` | Outlined text field with floating label | Rounded border field (`.roundedBorder`, iOS default) |
| `Plain` | No decoration | No decoration |

- `.label("Email")` is the floating label on Material and the placeholder-style label on iOS.
- `.supporting_text("We'll never share it")` and `.error(rx!(..))` show helper or error text below the field (Material) or below the field in secondary or red text (Cupertino).

## 6. Navigation and presentation

### `navigation_stack`

```rust
navigation_stack(home())
    .destination(|route: Route| match route {
        Route::Detail(id) => detail(id).any(),
        Route::Settings   => settings().any(),
    })

// inside a screen
view.navigation_title("Inbox")
    .navigation_title_mode(TitleMode::Large)      // iOS large title; Material large top app bar
    .toolbar((
        toolbar_item(button(Icon::Search, search)).placement(Placement::Trailing),
        toolbar_item(menu(Icon::More, (..))).placement(Placement::Trailing),
    ))
let nav = use_navigator::<Route>();              // in the screen's body
nav.push(Route::Detail(id));
nav.pop();
```

| | Material 3 | Cupertino |
|---|---|---|
| Bar | Top app bar (small / large), back arrow | Navigation bar (inline / large title), chevron back with previous title |
| Push transition | Shared-axis / fade-through | Slide from the right with parallax |
| Back | System back (hosts.md §7) | Edge swipe and back button |
| Native later | `MaterialToolbar` + fragments / `UINavigationController` | |

- Typed routes; the stack is also a state (`navigation_stack(home()).path(path_state)`) so apps can push, pop or reset it from code and deep links. Details in [app-basics.md](app-basics.md) §3.

### `tab_view`

```rust
tab_view((
    tab("Home", Icon::Home, home()),
    tab("Search", Icon::Search, search()),
    tab("Profile", Icon::Person, profile()).badge(rx!(unread.get())),
))
.selection(current_tab)
```

Material navigation bar at the bottom (Android) / tab bar (iOS). Each tab keeps its own `navigation_stack` and scroll position. Native later: `BottomNavigationView` / `UITabBarController`.

### `sheet`

```rust
view.sheet(show_filters, || filters())
    .detents(&[Detent::Medium, Detent::Large])     // iOS detents; Material: half / full
    .drag_indicator(true)
```

Material modal bottom sheet / iOS sheet with detents. Swipe down to dismiss; `.interactive_dismiss(false)` blocks it. Native later: `BottomSheetDialogFragment` / `UISheetPresentationController`.

`.full_screen_cover(show, view)` presents a full-screen modal.

### `alert` and `confirmation_dialog`

```rust
view.alert(show_delete, "Delete message?", (
    button("Delete", delete).role(Role::Destructive),
    button("Cancel", || {}).role(Role::Cancel),
))
.message("This cannot be undone.")

view.confirmation_dialog(show_share, "Share", (
    button("Copy link", copy_link),
    button("Message", message),
    button("Cancel", || {}).role(Role::Cancel),
))
```

| | Material 3 | Cupertino | Native later |
|---|---|---|---|
| `alert` | Dialog | Alert | `MaterialAlertDialogBuilder` / `UIAlertController(.alert)` |
| `confirmation_dialog` | Bottom sheet with actions | Action sheet | `BottomSheetDialog` / `UIAlertController(.actionSheet)` |

### `menu`

```rust
menu(Icon::More, (
    button(label("Edit", Icon::Pencil), edit),
    button(label("Delete", Icon::Trash), delete).role(Role::Destructive),
))
```

Material dropdown menu / iOS pull-down menu. Native later: `PopupMenu` / `UIMenu` on a button. Long-press context menus on any view are post-V1.

## 7. Theming the catalogue

```rust
App::new(root)
    .theme(Theme::platform()                       // default: Material on Android, Cupertino on iOS
        .accent(Color::hex(0x6750A4))
        .corner_scale(1.0)
        .font_family(Font::system()))
```

- `Theme::material()` or `Theme::cupertino()` forces one look on both platforms (for brand-driven apps or testing).
- Per-control overrides: `.button_style(..)`, `.toggle_style(..)`, `.picker_style(..)`, `.text_field_style(..)`, and the environment form `.environment_button_style(..)` to style a whole subtree.
- Colours are semantic tokens (`Color::PRIMARY`, `ON_PRIMARY`, `SURFACE`, `SECONDARY`, `ERROR`, `CARD`, `SEPARATOR`, ...), mapped to the Material 3 colour scheme on Android and the iOS system colours on iOS. Dynamic colour (Android 12+ wallpaper colours) via `Theme::platform().dynamic_color(true)`.

## 8. Milestones

| Milestone | Controls |
|---|---|
| **M1** Core | `vstack`, `hstack`, `zstack`, `spacer`, `divider`, `text`, `image` (assets, icons), `button`, `scroll`, `canvas`, `layout` |
| **M2** Text | `text_field`, `secure_field`, `search_field`, selectable `text` |
| **M3** App basics | `list` (+ swipe actions, refreshable), `lazy_vgrid`, `for_each`, `navigation_stack`, `tab_view`, `sheet`, `alert`, `confirmation_dialog`, `menu`, `toggle`, `radio_group`, `picker`, `slider`, `progress`, `label`, `image` (URL). Design: [app-basics.md](app-basics.md) |
| **M4** Polish | `date_picker`, `time_picker`; full Material and Cupertino styles for the controls listed in §1; `ButtonStyle` and other custom styles; dynamic colour; fonts bundled with the app (`Font::custom(..)` and families); custom animations (`.animation(..)` and an API to animate any value); file and folder pickers, with filters by type or extension, opening the system's pickers (Android's document picker, iOS's `UIDocumentPickerViewController`) |

## 9. After V1

Wheel picker style · stepper · long-press context menus · `form` / `section` grouped settings style · snackbar / toast · horizontal pager and carousel · `searchable` navigation-bar search · drag and drop · web view · map · video player · rich-text editor · charts library (paid add-on candidate). (Custom animations moved to M4.)

## 10. Decisions

Settled on 2026-12-02.

| Question | Decision |
|---|---|
| Checkbox on iOS | **Reminders-style circle** with a checkmark when `ToggleStyle::Checkbox` is requested (§4) |
| Horizontal pager / carousel | **After V1.** Until then, a horizontal `scroll` covers simple carousels |
| Date and time pickers | **Both in M3** (§4, §8), with compact and graphical styles |
| `weight` naming | **`.weight(..)` is the layout weight** (Compose's `Modifier.weight`); **`.font_weight(..)`** sets the font weight on text |

No control catalogue questions remain open.
