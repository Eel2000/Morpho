# Morpho text and IME — V1 design

Status: **Draft for review** · Date: 2026-12-02 · Expands §10 of [architecture.md](architecture.md). Host plumbing (event queue, request outbox, synchronous IME queries) is defined in [hosts.md](hosts.md).

Text is the centre of V1. A framework where typing feels wrong is rejected within minutes, whatever else it does well. This document defines how text is stored, edited, laid out, drawn, and connected to the platform keyboards.

---

## 1. Goals

- Typing that behaves exactly as users expect with **Gboard, Samsung Keyboard and SwiftKey** on Android and the **system keyboard** on iOS: autocorrect, suggestions, swipe typing, voice input, emoji.
- Correct **composition** for Chinese, Japanese and Korean input methods.
- Correct handling of **emoji and complex scripts**: skin tones, flags, family sequences (ZWJ), Arabic and Hebrew (right-to-left), Indic scripts.
- **Selection** with handles, a magnifier and a cut/copy/paste menu that feel at home on each platform.
- A design where a native `TextField` can replace the Skia-drawn one later without changing app code.

**Not in V1:** rich-text editing (styled spans inside an editable field), autofill from password managers, keyboard image/GIF insertion, spell-check underlines, inline predictions drawn by Morpho, vertical text.

## 2. Components

```
┌─────────────────────────────────────────────────────────────────────────┐
│ App: text_field(draft).keyboard(Keyboard::Email).on_submit(next)       │
├─────────────────────────────────────────────────────────────────────────┤
│ TextField control (core)     focus · gestures · binding · config       │
│        │                                                                │
│        ▼                                                                │
│ Editor (core)   text (rope) · selection · composing · undo · filters    │◄── IME bridge (host)
│        │                                                                │     Android InputConnection
│        ▼                                                                │     iOS UITextInput
│ TextLayout (trait; Skia impl)  shaping · hit-test · caret · rects       │
│        │                                                                │
│        ▼                                                                │
│ Text painting (Skia backend)   glyphs · caret · selection · handles     │
└─────────────────────────────────────────────────────────────────────────┘
```

| Component | Crate | Replaced by a native TextField later? |
|---|---|---|
| `TextField` control | core | No (its handler changes) |
| `Editor` | core | No for the binding; yes for editing (the native control edits) |
| `TextLayout` | trait in core, impl in `morpho-skia` | Yes |
| Painting and selection UI | `morpho-skia` | Yes |
| IME bridge | hosts | Yes (the native control talks to the keyboard itself) |

## 3. Positions and units

Mixing up text units is the most common source of text bugs (emoji that delete half a character, CJK input that jumps). Morpho makes the units explicit types.

| Type | Unit | Used by |
|---|---|---|
| `CharIdx` | Unicode scalar values (Rust `char`s) | The editor (native unit of `ropey`) |
| `Utf16Idx` | UTF-16 code units | Android and iOS keyboards, Skia's paragraph API |
| `ByteIdx` | UTF-8 bytes | Only when slicing Rust `&str` |

- They are distinct newtypes; converting requires the text (`rope.char_to_utf16(..)`), so a raw `usize` can never be passed in the wrong unit.
- All conversions live in one module, tested exhaustively (§12).
- **Grapheme boundaries:** cursor movement, backspace and selection by the user always move by whole grapheme clusters (what a user sees as one character: 👨‍👩‍👧 is one, ❤️ is one, é may be two `char`s). Boundaries come from `unicode-segmentation` over the rope's chunks.
- **Positions set by the keyboard** are accepted as long as they fall on a `char` boundary, even inside a grapheme cluster (Korean and some Indic keyboards rely on this). A position splitting a UTF-16 surrogate pair is snapped to the nearest boundary and logged in debug builds.
- **Affinity:** a caret position at a line wrap can be drawn at the end of one line or the start of the next. Every caret position carries `Affinity::Upstream | Downstream`.

## 4. The editor

### State

```rust
pub struct EditState {
    text: Rope,
    selection: Selection,              // anchor + focus (CharIdx); collapsed = caret
    composing: Option<Range<CharIdx>>, // text the keyboard is still composing (underlined)
}

pub struct Editor {
    state: EditState,
    config: FieldConfig,               // multiline, max_length, filter, secure, keyboard...
    undo: UndoStack,
    revision: u64,                     // increases on every change
    batch_depth: u32,                  // > 0 while the keyboard is in a batch edit
    pending: ImeUpdate,                // what to tell the keyboard when the batch ends
}
```

Invariants, checked in debug builds after every command:

- The selection and composing range are inside the text and on `char` boundaries.
- Text does not contain a newline unless `multiline`.
- `revision` increases on every change of text, selection or composing range.

### Commands

All input, from the keyboard or from gestures and menus, becomes platform-neutral commands. Platform quirks (Android's relative cursor positions, UTF-16 counts) are translated by the bridge before reaching the editor.

| Command | Meaning |
|---|---|
| `SetComposing { text, cursor }` | Replace the composing range (or the selection, if none) with `text`, mark it as composing, put the caret at `cursor` |
| `Commit { text, cursor }` | Replace the composing range (or selection) with `text`, end composition, put the caret at `cursor` |
| `SetComposingRegion(range)` | Mark existing text as composing (keyboards do this to re-edit a word) |
| `FinishComposing` | Keep the text, end composition |
| `Replace { range, text }` | Replace any range (autocorrect, iOS `replaceRange`) |
| `DeleteSurrounding { before, after }` | Delete around the selection, counted in `char`s |
| `SetSelection(sel)` | Move the caret or selection |
| `Backspace`, `DeleteForward` | By grapheme; by word with a modifier key |
| `InsertNewline` | Newline if multiline; otherwise triggers submit |
| `Move { unit, direction, extend }` | Unit: grapheme, word, line, paragraph, document |
| `SelectAll`, `Cut`, `Copy`, `Paste` | Clipboard through `HostServices` |
| `Undo`, `Redo` | §4 undo |
| `BeginBatch`, `EndBatch` | Group commands; notify the keyboard once at the end |

### Filters and limits

`max_length`, input filters (digits only, no spaces) and app-side transformations apply **only to committed text, never while composing**. Applying them during composition breaks CJK input: a Japanese user typing "とうきょう" before converting to "東京" would be cut off at the limit mid-word. When composition ends, the filter runs once; if it changes the text, the keyboard is told with a full restart (§7).

### Undo

- Each command creates an undo step; consecutive typing within 1 second is merged into one step, as on both platforms.
- Composition is never split: the whole composed word is one step.
- Undo and redo are rejected while a batch edit is open (from XenoUI).
- Programmatic changes from the app (setting the bound state) clear the redo stack.
- Ctrl+Z / Ctrl+Shift+Z (Ctrl+Y) on Android and ⌘Z / ⇧⌘Z on iOS map to `Undo` / `Redo`. On iOS they reach the input view through its undo manager (§10), as shake-to-undo does.
- Undo and redo restart the keyboard, so it stops suggesting from the undone text.

## 5. Binding to app state

`text_field(draft)` binds the editor to a `State<String>`.

- **Editor → state:** after each change, the new text is written to `draft`. The text **includes composing text**, matching what the user sees (this is what SwiftUI and Compose do). Apps that must ignore uncommitted text can read `field.is_composing()`.
- **State → editor:** when the app sets `draft` (for example `draft.take()` after sending a message), the editor finishes any composition, replaces its text, places the caret at the end, and tells the keyboard with a full restart.
- **Loop prevention:** the editor records the revision it wrote; when the state's effect fires with that same value, it is ignored.
- **Cost:** writing a `String` per keystroke is O(length), fine for form fields. Large documents will use a future `text_editor(doc)` bound to a rope-backed `State<TextDoc>`.

### Editing state that survives rebuilds

By default the editor belongs to the `TextField` node. If that node is rebuilt (for example inside `when` or `switch`), the text survives through the bound state, but the selection, scroll position and undo history are lost.

Apps that need them to survive can create the editing state themselves, like XenoUI's `TextEditController` or Compose's `TextFieldState`:

```rust
let message = text_field_state();          // Copy handle: text, selection, undo history
text_field(message).placeholder("Message")
message.text()                             // read
message.set_text("")                       // write (treated as an app change, §7)
```

`text_field(draft)` with a plain `State<String>` stays the simple default.

## 6. Text layout

```rust
pub trait TextLayout {
    fn size(&self) -> Size;
    fn lines(&self) -> &[LineMetrics];                    // baseline, ascent, descent, range
    fn hit_test(&self, point: Point) -> (Utf16Idx, Affinity);
    fn caret_rect(&self, pos: Utf16Idx, affinity: Affinity) -> Rect;
    fn selection_rects(&self, range: Range<Utf16Idx>) -> Vec<(Rect, Direction)>;
    fn word_boundary(&self, pos: Utf16Idx) -> Range<Utf16Idx>;
    fn line_boundary(&self, pos: Utf16Idx) -> Range<Utf16Idx>;
}
```

The Skia implementation uses Skia's paragraph module (SkParagraph), which brings HarfBuzz shaping, ICU line breaking and bidirectional text, and font fallback through the system font manager. Skia's paragraph API works in UTF-16 offsets, the same unit the keyboards use (to be verified at M2).

- **Caching:** a paragraph is rebuilt only when text, style or width changes. Multiline fields split text at `\n` and cache one paragraph per line of text, so typing re-shapes only the edited paragraph.
- **Layout snapshots are tied to a text version** (from XenoUI's `CaptureLayoutViewport`). A field's layout snapshot holds the editor `revision` it was built from, the paragraphs, the field's internal scroll offset and its transform to window coordinates. Geometry answers (caret, rectangles, hit-tests) are only ever computed from a snapshot whose revision equals the editor's; a mismatched snapshot is rebuilt first. A paragraph cached separately from its text version is a bug.
- **Composing underline** and selection highlight are drawn by Morpho on top of the paragraph, not baked into it, so selection changes never trigger re-shaping.
- **Fonts:** system fonts (Roboto, San Francisco, Noto CJK, colour emoji) through Skia's font manager; app fonts registered with `App::fonts(..)`.
- **Display-only rich text:** `text(..)` accepts styled spans (bold, italic, colour, links) in V1. Editable fields are plain text.
- **Bidirectional text:** layout and drawing are fully bidi-aware. Arrow-key cursor movement in V1 is logical (follows memory order); visual movement is post-V1.

## 7. Talking to the keyboard

### Synchronous queries

Keyboards ask questions that need an answer immediately (hosts.md §2, exception 3). Each focused field registers an `ImeTarget` with the host:

```rust
pub struct ImeTarget(Rc<RefCell<FieldIme>>);   // editor + latest layout + field-to-window transform
```

The host answers queries (text before or after the caret, selected text, caret rectangle, rectangles for a range, position at a point) from this cell **without entering the reactive runtime**. Commands are applied to the editor in the same cell immediately, so a keyboard that sends a command and then queries sees the new state. The rest (updating `draft`, re-layout, repaint) is queued and happens in the next frame. If a geometry query arrives after a text change but before re-layout, the paragraph is laid out on demand.

### Sessions and generations

From XenoUI's `TextInputCoordinator`:

- A **session** starts when a field gains focus and ends when it loses focus, is removed, or the app goes to the background. At most one session is active.
- Each session gets a **generation number**. Every call from the platform bridge carries the generation it was opened with; calls with an old generation are ignored (and logged in debug builds). This handles late callbacks, for example a keyboard call meant for field A arriving after focus moved to field B.
- Ending a session closes the keyboard connection, stops the caret timer and releases the `ImeTarget`.
- On iOS each session also gets a **new input view** (§9).

### Defensive input

Keyboards sometimes send positions outside the text or counts larger than the text (Flutter's Android code clamps for this reason). The bridge clamps every incoming position and count into range before building a command. Out-of-range values are logged in debug builds and never cause a panic.

### Notifying the keyboard

After each change the editor produces an `ImeUpdate`, which goes into the host outbox:

| Change origin | Android | iOS |
|---|---|---|
| Keyboard itself (`Commit`, `SetComposing`...) | `updateSelection` only, never a restart | Nothing extra (UIKit already knows) |
| User gesture (tap, drag handles, menu) | `updateSelection` | `inputDelegate.selectionWillChange / DidChange` |
| App code (bound state changed) or a filter changed committed text | `restartInput` | `inputDelegate.textWillChange / textDidChange` |
| Focus moved to another field | `restartInput` with the new field's config | Resign and become first responder |

Echoing the keyboard's own changes back as a restart is a classic bug: Gboard resets its suggestions and swipe typing breaks. The origin column exists to prevent exactly that. Every change records its `ChangeOrigin` (`Keyboard`, `Gesture`, `App`, `Filter`) together with the editor `revision`, which also makes loops (app → editor → keyboard → app) visible in debug logs.

On iOS, the `inputDelegate` notifications are sent **only** for `Gesture`, `App` and `Filter` changes, never around keyboard-originated ones. Flutter found that unnecessary `textWillChange` / `textDidChange` calls can break input (Flutter issue 133908).

### Batches

Android's `beginBatchEdit` / `endBatchEdit` and iOS's grouped changes map to `BeginBatch` / `EndBatch`. While a batch is open, commands apply immediately but the single `ImeUpdate` is sent when the batch closes.

## 8. Android bridge

`MorphoInputView` (Kotlin, in the `morpho-android` crate's `android/` folder) is a focusable `View` placed over the Skia surface. It returns a `MorphoInputConnection` from `onCreateInputConnection`, filled from the focused field's config.

| `InputConnection` method | Editor command / answer |
|---|---|
| `commitText(text, newCursorPosition)` | `Commit` (relative cursor converted to absolute) |
| `setComposingText(text, newCursorPosition)` | `SetComposing` |
| `setComposingRegion(start, end)` | `SetComposingRegion` (UTF-16 → `CharIdx`) |
| `finishComposingText()` | `FinishComposing` |
| `deleteSurroundingText(before, after)` | `DeleteSurrounding` (UTF-16 counts converted) |
| `deleteSurroundingTextInCodePoints(before, after)` | `DeleteSurrounding` |
| `setSelection(start, end)` | `SetSelection` |
| `getTextBeforeCursor / getTextAfterCursor / getSelectedText` | Synchronous query |
| `getExtractedText(request, flags)` | Synchronous query; also sets the extracted-text monitor flag |
| `sendKeyEvent(event)` | `DEL` → `Backspace`, `FORWARD_DEL` → `DeleteForward`, `ENTER` → `InsertNewline`, arrows → `Move` (some keyboards send these instead of text commands) |
| `performEditorAction(action)` | Submit with the field's action (done, next, search, send, go) |
| `performContextMenuAction(id)` | `SelectAll`, `Cut`, `Copy`, `Paste` |
| `beginBatchEdit / endBatchEdit` | `BeginBatch` / `EndBatch` |
| `requestCursorUpdates(mode)` | Start or stop sending `updateCursorAnchorInfo` (caret and character positions, used by handwriting and some CJK keyboards) |
| `commitContent(..)` | Not supported in V1 (images and GIFs from the keyboard) |

`EditorInfo` mapping:

| Morpho | `inputType` / `imeOptions` |
|---|---|
| `Keyboard::Text` | `TYPE_CLASS_TEXT` (+ `AUTO_CORRECT`, `CAP_SENTENCES` by default) |
| `Keyboard::Email` | `TYPE_TEXT_VARIATION_EMAIL_ADDRESS` |
| `Keyboard::Url` | `TYPE_TEXT_VARIATION_URI` |
| `Keyboard::Number` / `Decimal` | `TYPE_CLASS_NUMBER` (+ `FLAG_DECIMAL`) |
| `Keyboard::Phone` | `TYPE_CLASS_PHONE` |
| `secure_field` | `TYPE_TEXT_VARIATION_PASSWORD`, `FLAG_NO_PERSONALIZED_LEARNING` |
| `.autocorrect(false)` | `TYPE_TEXT_FLAG_NO_SUGGESTIONS` |
| `.capitalization(..)` | `CAP_CHARACTERS` / `CAP_WORDS` / `CAP_SENTENCES` |
| `.submit_label(Submit::Done / Next / Search / Send / Go)` | `IME_ACTION_DONE / NEXT / SEARCH / SEND / GO` |
| Multiline | `TYPE_TEXT_FLAG_MULTI_LINE` |

All methods run on the main thread, which is where `InputConnection` calls arrive by default.

Lessons from Flutter's Android code:

- **`getExtractedText` must be complete, not a stub.** Samsung Keyboard uses it instead of `getTextBeforeCursor` / `getTextAfterCursor`, and it may keep stale state otherwise.
- **Backspace usually arrives as `deleteSurroundingText`**, not as a `KEYCODE_DEL` key event. Both paths must work.
- **Disabling suggestions needs two flags.** Some devices ignore `TYPE_TEXT_FLAG_NO_SUGGESTIONS` alone; `.autocorrect(false)` also sets `TYPE_TEXT_VARIATION_VISIBLE_PASSWORD` on text fields (not on email or URL fields, where it would change the keyboard layout).
- **`updateSelection` after every change** is cheap: `InputMethodManager` skips it when nothing changed.
- **Restart when app code changes the composing region** while the user is composing; many keyboards don't expect the editor to change composition and need a reset.

## 9. iOS bridge

`MorphoTextInputView` is a `UIView` subclass defined in Rust with `objc2`, conforming to `UITextInput` (and so `UIKeyInput`) and `UITextInputTraits`.

- **Positions and ranges:** `MorphoTextPosition` (holds a `Utf16Idx` and affinity) and `MorphoTextRange` subclass `UITextPosition` and `UITextRange`.
- **Editing:** `insertText` → `Commit`; `deleteBackward` → `Backspace`; `setMarkedText:selectedRange:` → `SetComposing`; `unmarkText` → `FinishComposing`; `replaceRange:withText:` → `Replace`; `setSelectedTextRange:` → `SetSelection`.
- **Queries:** `textInRange:`, `markedTextRange`, `selectedTextRange`, `positionFromPosition:offset:`, `offsetFromPosition:toPosition:`, `comparePosition:toPosition:`, `beginningOfDocument`, `endOfDocument`, `firstRectForRange:`, `caretRectForPosition:`, `selectionRectsForRange:`, `closestPositionToPoint:`, `characterRangeAtPoint:`, `baseWritingDirectionForPosition:`.
- **Tokenizer:** `UITextInputStringTokenizer` (word and sentence boundaries for the keyboard).
- **Traits:** `keyboardType`, `returnKeyType`, `autocapitalizationType`, `autocorrectionType`, `spellCheckingType`, `secureTextEntry`, `textContentType` (prepared for autofill later) mapped from `FieldConfig`, as in the Android table.
- **Notifications:** `inputDelegate` calls as in §7, never around keyboard-originated changes.
- **"Will" sees the old state.** The keyboard may edit from inside `selectionWillChange` / `textWillChange` (to commit the word it was building), using offsets it reads at that moment. So the view answers queries from a cached snapshot that is refreshed only after "will" was sent. For a touch, the host sends `selectionWillChange` when the finger goes down and `selectionDidChange` after it lifts (`input::begin_touch` / `end_touch`), holding back selection notifications in between, so a long press or handle drag is one change to the keyboard, not one per frame.
- **The keyboard accepts words on every selection change.** It replaces the word before the caret with itself (`Editor` treats an identical `Replace` as a no-op that keeps the caret) and may insert a space after it. To keep it from splitting a word around a caret placed mid-word, `smartInsertDeleteType` is `No` and `characterRangeByExtendingPosition:inDirection:` returns everything on that side of the position.
- **A new input view per session.** UIKit ties keyboard state to the identity of the view, so reusing one view across fields leaks state between them (Flutter issue 79031). Each session (§7) creates a fresh `MorphoTextInputView`; the old one is removed after it resigns first responder, to avoid keyboard flicker.
- **The view is invisible and sized to the field.** Its frame matches the focused field's rectangle (so iOS positions the autocorrect bubble and future Scribble support correctly) and its `tintColor` is clear, so UIKit draws no caret of its own. Morpho draws the caret and selection (§10).
- **Edit menu:** shown through `UIEditMenuInteraction` on iOS 16+ (§10).

## 10. Selection and editing UI

Morpho draws, styled per platform:

| Element | Android (Material) | iOS (Cupertino) |
|---|---|---|
| Caret | 2 dp, accent colour, blinks; solid while typing | 2 pt, accent colour, fades; solid while typing |
| Tap in text | Caret at the exact position; tapping the caret shows the menu | Caret at the nearest word edge; tapping again shows the menu |
| Double tap | Select word | Select word |
| Long press | Select word, show handles and menu | Show the magnifier and move the caret |
| Handles | Teardrop handles below the text | Lollipop handles at selection ends |
| Magnifier | Shown while dragging a handle | Shown while moving the caret or a handle |
| Menu | Floating toolbar drawn by Morpho: Cut · Copy · Paste · Select all | **Native** edit menu (`UIEditMenuInteraction`) on iOS 16+, with system items such as Look Up and Translate; Morpho-drawn on iOS 15 |

**Why the iOS menu is native:** since iOS 16, an app that reads the clipboard itself shows an "Allow Paste?" prompt every time. Paste from the native edit menu does not. A Morpho-drawn Paste button would prompt on every paste, so Flutter made the same choice (`SystemContextMenu`). Android has no such prompt, so its menu stays Morpho-drawn in V1.

- **Caret painting** uses its own small layer, so blinking repaints only the caret, never the text. (V1 so far repaints the frame; between flips the host sleeps until `App::wake_in()`, so an idle focused field costs two frames a second.)
- **Gestures are a host choice:** `App::set_text_gestures(TextGestures::Ios)` on iOS, `Android` (the default) elsewhere. On iOS a tap snaps to the nearer word edge: the keyboard assumes the caret never rests inside a word after a tap; when it did, the next tap made it commit the first half of the word as a word of its own.
- **Long press** fires after 0.5 s without moving past the touch slop (the deadline is part of `App::wake_in()`). Android selects the word and shows handles, and a drag extends the selection word by word; iOS moves the caret under the finger until it lifts.
- **Edit menu:** opens when a touch selection ends and when the caret is tapped; closes on typing (not on the keyboard marking or finishing a word, which Samsung Keyboard does after a selection), on any other touch and on a focus change. Items come from `App::edit_actions()`. Copy and Cut send `ImeRequest::SetClipboard`; Paste on Android sends `ImeRequest::Paste` and the host answers with `App::ime_paste`; on iOS the input view reads the pasteboard inside `paste:`. Cut and Paste restart the keyboard (origin `App`).
- **Keyboard navigation:** Up and Down move by laid-out row (`MoveUnit::Row`), keeping a goal x across rows until the caret moves another way; Home and End (`MoveUnit::Line`) go to the ends of the laid-out row. Core rewrites these moves through the layout (`App::ime_position_by_rows` for iOS's `positionFromPosition:inDirection:offset:`); the editor alone falls back to hard lines.
- **Hardware shortcuts:** Android maps Ctrl+A / C / X / V / Z / Shift+Z / Y in `nativeImeEdit` (`KEY`), and Cut / Copy / Paste go through the same path as the menu. iOS uses the system's standard actions: `cut:`, `copy:`, `paste:`, `selectAll:`, `undo:` and `redo:`. For ⌘Z, UIKit checks `canPerformAction(undo:)`, then calls `undo` on the undo manager of the first responder that says yes to `canPerformAction(undoManager)`; the input view returns a `NSUndoManager` subclass backed by the editor's history. Key commands for ⌘Z do not work: the system menu's command wins.
- **After a scroll** that hid the edit menu, it opens again over the selection when the drag ends.
- **Handles** show while the focused selection was made by touch and is not empty (Android: long press; iOS: double tap). They are painted after the tree, grabbed within 22 px, keep the finger's offset from the tip while dragged, swap ends rather than collapse, and hide when an end scrolls outside the field.
- **Magnifier:** while a handle is dragged (both platforms) and while an iOS long press moves the caret, a loupe shows the text under the finger enlarged: Android 100 x 48 dp at 1.25x with its centre 42 dp above the row (`Magnifier.Builder`'s defaults), iOS a 112 x 44 pt capsule at 1.5x. It follows the finger along the row, never past the field's text, and stays on the row's middle whatever the finger's height. When the status bar or the window's top leaves no room above the row, it goes below. Core emits `DrawCmd::Magnifier { source, dest, radius }` after the tree and before the handles and menu; the backend copies the pixels already drawn in `source` and draws them scaled into `dest` over a soft shadow, so the handles are not in the loupe (as on Android, where they are separate windows).
- **Single-line fields** scroll horizontally to keep the caret visible; **multiline fields** grow up to `.line_limit(..)`, then scroll.
- **Secure fields** draw bullets, show the last typed character briefly on Android only, and disable Cut and Copy.
- **Focus:** `.focused(state)` binds focus to a `State<bool>` (or an enum for several fields), like SwiftUI's `@FocusState`. `Submit::Next` moves focus to the next field in layout order.
- **Keyboard avoidance:** when a field gains focus or the caret moves, the nearest scroll container scrolls so the caret rectangle is above the keyboard inset (hosts.md §5). Morpho reads keyboard insets rather than relying on Android's `adjustResize`, which no longer resizes edge-to-edge apps (enforced from Android 15).
- **Scroll arbitration** (from XenoUI): a multiline field that scrolls internally may sit inside a scrolling page. Revealing the caret first scrolls the field's own content, then the enclosing containers outward, only as far as needed. Dragging inside a field scrolls the field until it reaches its end, then hands the drag to the page.

## 11. Performance budgets

| Operation | Budget (mid-range Android phone) |
|---|---|
| One keystroke in a 1,000-character field: command, layout, paint | ≤ 4 ms |
| Synchronous keyboard query | ≤ 0.5 ms |
| Caret blink frame | Repaints only the caret layer |
| Focusing a field to keyboard request | Same frame |

## 12. Testing

| Kind | What | Where |
|---|---|---|
| Unit | Every command's semantics, filters, undo merging, binding round-trips | Desktop CI |
| Unit conversions | `CharIdx` ↔ `Utf16Idx` ↔ `ByteIdx` on a corpus of emoji, ZWJ sequences, flags, CJK, Arabic, Devanagari, combining marks | Desktop CI |
| Property tests | Random command sequences (`proptest`); invariants from §4 hold after every step; no panic on any input, including out-of-range positions | Desktop CI |
| Session tests | Late callback from the previous field is ignored; rebuilding the UI while the keyboard is open keeps focus and composition; undo during a batch is rejected | Desktop CI (`TestHost`) |
| IME replay | Recorded traces from real keyboards replayed against the editor; final text, selection and emitted updates compared | Desktop CI |
| Device checklist | §13, by hand on real devices before each release | Android phone, iPhone |

**Recording traces:** debug builds of the Android host have a recording switch that logs every `InputConnection` call with its arguments and return value to a file. The iOS host does the same for `UITextInput`. Recorded files are checked into the test corpus, one per scenario: Gboard autocorrect, Gboard swipe typing, Samsung Keyboard, SwiftKey, Gboard voice input, Japanese (Gboard and iOS), Chinese Pinyin, Korean, emoji with skin tones and ZWJ, Arabic.

## 13. V1 acceptance checklist

On Android (Gboard, Samsung Keyboard) and iOS (system keyboard):

- [ ] Typing, autocorrect and suggestion taps produce the expected text
- [ ] Swipe typing (Gboard, iOS) inserts words with correct spacing
- [ ] Voice input inserts text
- [ ] Japanese and Chinese composition: underline shown, conversion candidates work, filters wait for commit
- [ ] Korean jamo compose into syllables correctly
- [ ] Emoji with skin tones, flags and family sequences insert, delete and select as one character
- [ ] Arabic text displays right-to-left; mixed Arabic and English selects sensibly
- [ ] Cut, copy, paste, select all, from the menu and hardware shortcuts (iOS simulator: ⌘A, ⌘Z, ⇧⌘Z checked)
- [ ] Up and Down keep the caret's x across wrapped rows (iOS simulator: checked)
- [ ] Selection handles drag correctly across line wraps
- [ ] Keyboard types and submit labels match the config; `Submit::Next` moves focus
- [ ] The focused field stays visible above the keyboard
- [ ] Setting the bound state from code updates the field and the keyboard without breaking suggestions
- [ ] Secure field masks text and disables copying
- [ ] Undo and redo work, and a composed word is one undo step

## 14. Decisions and remaining questions

### Decided (2026-12-02)

- **Keyboard connection:** Morpho implements Android's `InputConnection` and iOS's `UITextInput` directly, with the Rust editor as the single source of truth. Hidden native editors (XenoUI's ADR-002) were considered and rejected for Morpho: they need a second copy of the text kept in sync, and their text layout can disagree with Skia's.
- **iOS selection UI:** Morpho draws the caret, handles and magnifier; the edit menu is native on iOS 16+ (§10). `UITextInteraction` is not used in V1.
- **Android edit menu:** Morpho-drawn in V1 (as Flutter does); the system floating toolbar may come later.
- **Autofill:** not in V1, but the API is reserved now so V1.1 needs no app changes: `.content_type(ContentType::Email | Username | Password | NewPassword | OneTimeCode | ..)` on fields and an `autofill_group(..)` container. In V1, `content_type` already sets iOS's `textContentType` and Android's `autofillHints` on the input view, so keyboards can offer suggestions such as one-time codes; full password-manager autofill comes in V1.1. Flutter's implementation (Android Autofill virtual structure, iOS `textContentType` with hidden views) is the reference.
- **Binding during composition:** the bound `State<String>` includes composing text, as Flutter, SwiftUI and Compose do (§5).

No text and IME questions remain open.

## 15. Prior art

| Source | What was taken |
|---|---|
| Flutter engine, Android: `InputConnectionAdaptor`, `TextInputPlugin`, `ListenableEditingState` | Restart rules, Samsung `getExtractedText`, two-flag suggestion disabling, clamping, backspace via `deleteSurroundingText`, autofill reference |
| Flutter engine, iOS: `FlutterTextInputPlugin.mm` | New input view per session, invisible view with clear tint, cautious `inputDelegate` use, native edit menu on iOS 16+, autofill reference |
| XenoUI docs: text input and native, runtime, decisions V1 | Session generations, layout snapshots tied to a text version, editing state that survives rebuilds, undo rules, change origins, scroll arbitration, test cases, accessibility as an early risk |

Links: [Flutter Android source](https://github.com/flutter/flutter/tree/master/engine/src/flutter/shell/platform/android/io/flutter/plugin/editing) · [Flutter iOS source](https://api.flutter.dev/ios-embedder/_flutter_text_input_plugin_8mm_source.html) · [XenoUI text input and native](https://eel2000.github.io/XenoUI.Docs/architecture/text-input-and-native/)
