//! The keyboard bridge's Rust half (docs/text-ime.md §8): the
//! `nativeIme*` calls from `MorphoInputConnection`, and the requests sent to
//! `MorphoIme.request` after each frame.

use std::cell::Cell;

use jni_sys::{
    jboolean, jclass, jint, jintArray, jlong, jmethodID, jstring, jvalue, JNIEnv, JNI_FALSE,
    JNI_OK, JNI_TRUE, JNI_VERSION_1_6,
};
use morpho_core::edit::{
    Capitalization, Command, Direction, EditAction, ImeRequest, InputConfig, Keyboard, MoveUnit,
    Selection, Submit, Utf16Idx,
};

use super::{with_host, HOST};

// `MorphoIme` ops.
const COMMIT: i32 = 0;
const COMPOSE: i32 = 1;
const COMPOSING_REGION: i32 = 2;
const FINISH_COMPOSING: i32 = 3;
const DELETE_SURROUNDING: i32 = 4;
const DELETE_SURROUNDING_CODE_POINTS: i32 = 5;
const SET_SELECTION: i32 = 6;
const KEY: i32 = 7;
const ACTION: i32 = 8;
const BEGIN_BATCH: i32 = 9;
const END_BATCH: i32 = 10;
const SELECT_ALL: i32 = 11;
const CUT: i32 = 12;
const PASTE: i32 = 13;
const MENU_PASTE: i32 = 14;
const CLIPBOARD: i32 = 15;

// `MorphoIme.request` kinds.
const SHOW: i32 = 0;
const HIDE: i32 = 1;
const RESTART: i32 = 2;
const UPDATE: i32 = 3;
const PASTE_CLIP: i32 = 4;

// `android.view.KeyEvent`.
const KEYCODE_DPAD_UP: i32 = 19;
const KEYCODE_DPAD_DOWN: i32 = 20;
const KEYCODE_DPAD_LEFT: i32 = 21;
const KEYCODE_DPAD_RIGHT: i32 = 22;
const KEYCODE_ENTER: i32 = 66;
const KEYCODE_DEL: i32 = 67;
const KEYCODE_FORWARD_DEL: i32 = 112;
const KEYCODE_MOVE_HOME: i32 = 122;
const KEYCODE_MOVE_END: i32 = 123;
const KEYCODE_NUMPAD_ENTER: i32 = 160;
const KEYCODE_A: i32 = 29;
const KEYCODE_C: i32 = 31;
const KEYCODE_V: i32 = 50;
const KEYCODE_X: i32 = 52;
const KEYCODE_Y: i32 = 53;
const KEYCODE_Z: i32 = 54;
const META_SHIFT_ON: i32 = 0x1;
const META_CTRL_ON: i32 = 0x1000;

// `android.text.InputType`.
const TYPE_CLASS_TEXT: i32 = 0x1;
const TYPE_CLASS_NUMBER: i32 = 0x2;
const TYPE_CLASS_PHONE: i32 = 0x3;
const TYPE_TEXT_VARIATION_URI: i32 = 0x10;
const TYPE_TEXT_VARIATION_EMAIL_ADDRESS: i32 = 0x20;
const TYPE_TEXT_VARIATION_PASSWORD: i32 = 0x80;
const TYPE_TEXT_VARIATION_VISIBLE_PASSWORD: i32 = 0x90;
const TYPE_TEXT_FLAG_CAP_CHARACTERS: i32 = 0x1000;
const TYPE_TEXT_FLAG_CAP_WORDS: i32 = 0x2000;
const TYPE_TEXT_FLAG_CAP_SENTENCES: i32 = 0x4000;
const TYPE_TEXT_FLAG_AUTO_CORRECT: i32 = 0x8000;
const TYPE_TEXT_FLAG_MULTI_LINE: i32 = 0x20000;
const TYPE_TEXT_FLAG_NO_SUGGESTIONS: i32 = 0x80000;
const TYPE_NUMBER_FLAG_DECIMAL: i32 = 0x2000;

// `android.view.inputmethod.EditorInfo`.
const IME_ACTION_GO: i32 = 2;
const IME_ACTION_SEARCH: i32 = 3;
const IME_ACTION_SEND: i32 = 4;
const IME_ACTION_NEXT: i32 = 5;
const IME_ACTION_DONE: i32 = 6;
const IME_FLAG_NO_PERSONALIZED_LEARNING: i32 = 0x0100_0000;
const IME_FLAG_NO_FULLSCREEN: i32 = 0x0200_0000;
const IME_FLAG_NO_ENTER_ACTION: i32 = 0x4000_0000;

// The initialiser is const; the lint misfires on it.
#[allow(clippy::missing_const_for_thread_local)]
mod tls {
    use super::{jclass, jmethodID, Cell};
    thread_local! {
        /// `MorphoIme` (a global reference) and its static `request` method.
        pub(super) static REQUEST: Cell<Option<(jclass, jmethodID)>> = const { Cell::new(None) };
        /// `MorphoIme.clip(String)`, in the same class.
        pub(super) static CLIP: Cell<Option<jmethodID>> = const { Cell::new(None) };
    }
}
use tls::{CLIP, REQUEST};

/// Finds `MorphoIme.request`. Called from `nativeCreate`, on a thread whose
/// class loader sees the app's classes (a frame callback's would not).
///
/// # Safety
/// `env` must be the live JNI env of the main thread.
pub(super) unsafe fn init(env: *mut JNIEnv) {
    // SAFETY: guaranteed by the caller; the functions are in every JNI table.
    unsafe {
        let f = &**env;
        let class = (f.FindClass.unwrap())(env, c"dev/morpho/MorphoIme".as_ptr());
        if class.is_null() {
            (f.ExceptionClear.unwrap())(env);
            super::log_error("Morpho: dev.morpho.MorphoIme not found; no keyboard");
            return;
        }
        let method =
            (f.GetStaticMethodID.unwrap())(env, class, c"request".as_ptr(), c"(IJIIII)V".as_ptr());
        if method.is_null() {
            (f.ExceptionClear.unwrap())(env);
            super::log_error("Morpho: MorphoIme.request not found; no keyboard");
            return;
        }
        let clip = (f.GetStaticMethodID.unwrap())(
            env,
            class,
            c"clip".as_ptr(),
            c"(Ljava/lang/String;)V".as_ptr(),
        );
        if clip.is_null() {
            (f.ExceptionClear.unwrap())(env);
            super::log_error("Morpho: MorphoIme.clip not found; Copy and Cut do nothing");
        } else {
            CLIP.set(Some(clip));
        }
        let global = (f.NewGlobalRef.unwrap())(env, class);
        REQUEST.set(Some((global, method)));
    }
}

/// This thread's JNI env, if the JVM knows it: always on the main thread.
pub(super) fn main_env() -> Option<*mut JNIEnv> {
    let vm = ndk_context::android_context()
        .vm()
        .cast::<jni_sys::JavaVM>();
    if vm.is_null() {
        return None;
    }
    let mut env: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `vm` is the process's JavaVM; GetEnv fails, and changes
    // nothing, on a thread that is not attached.
    let ok = unsafe { ((**vm).GetEnv.unwrap())(vm, &mut env, JNI_VERSION_1_6) };
    (ok == JNI_OK && !env.is_null()).then_some(env.cast())
}

/// Sends the app's keyboard requests to Kotlin. Called after a frame, with
/// the host not borrowed: the calls may come straight back into Rust
/// (`onCreateInputConnection`).
pub(super) fn flush_requests() {
    let requests = HOST.with_borrow_mut(|host| {
        host.as_mut()
            .map(|h| h.ui.take_ime_requests())
            .unwrap_or_default()
    });
    if requests.is_empty() {
        return;
    }
    let (Some((class, method)), Some(env)) = (REQUEST.get(), main_env()) else {
        return;
    };
    for request in requests {
        let (kind, session, a, b, c, d) = match request {
            ImeRequest::SetClipboard(text) => {
                // SAFETY: `env` is the main thread's, `class` is `MorphoIme`.
                unsafe { set_clip(env, class, &text) };
                continue;
            }
            ImeRequest::Paste { session } => (PASTE_CLIP, session, 0, 0, 0, 0),
            // Android's edit menu is drawn by Morpho.
            ImeRequest::ShowMenu { .. } | ImeRequest::HideMenu => continue,
            ImeRequest::Show { session, config } => {
                let (input_type, options) = editor_info(&config);
                (SHOW, session, input_type, options, 0, 0)
            }
            ImeRequest::Hide => (HIDE, 0, 0, 0, 0, 0),
            ImeRequest::Restart { session } => (RESTART, session, 0, 0, 0, 0),
            ImeRequest::Update {
                session,
                selection,
                composing,
                ..
            } => {
                let (cs, ce) = composing.map_or((-1, -1), |(s, e)| (s as i32, e as i32));
                (
                    UPDATE,
                    session,
                    selection.0 as i32,
                    selection.1 as i32,
                    cs,
                    ce,
                )
            }
        };
        let args = [
            jvalue { i: kind },
            jvalue {
                j: session as jlong,
            },
            jvalue { i: a },
            jvalue { i: b },
            jvalue { i: c },
            jvalue { i: d },
        ];
        // SAFETY: `class` is a live global reference and `method` its static
        // `request(IJIIII)V`; `args` matches that signature.
        unsafe {
            let f = &**env;
            (f.CallStaticVoidMethodA.unwrap())(env, class, method, args.as_ptr());
            if (f.ExceptionCheck.unwrap())(env) == JNI_TRUE {
                (f.ExceptionDescribe.unwrap())(env);
                (f.ExceptionClear.unwrap())(env);
            }
        }
    }
}

/// Calls `MorphoIme.clip(text)`.
///
/// # Safety
/// `env` is the main thread's live env and `class` is `MorphoIme`.
unsafe fn set_clip(env: *mut JNIEnv, class: jclass, text: &str) {
    let Some(method) = CLIP.get() else {
        return;
    };
    // UTF-16, not modified UTF-8, so emoji survive.
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: guaranteed by the caller; `units` outlives `NewString`, which
    // copies it; `method` is `clip(Ljava/lang/String;)V` on `class`.
    unsafe {
        let f = &**env;
        let string = (f.NewString.unwrap())(env, units.as_ptr(), units.len() as i32);
        if string.is_null() {
            (f.ExceptionClear.unwrap())(env);
            return;
        }
        let args = [jvalue { l: string }];
        (f.CallStaticVoidMethodA.unwrap())(env, class, method, args.as_ptr());
        if (f.ExceptionCheck.unwrap())(env) == JNI_TRUE {
            (f.ExceptionDescribe.unwrap())(env);
            (f.ExceptionClear.unwrap())(env);
        }
        (f.DeleteLocalRef.unwrap())(env, string);
    }
}

/// `EditorInfo.inputType` and `imeOptions` for a field (text-ime.md §8).
pub fn editor_info(config: &InputConfig) -> (i32, i32) {
    let mut input = match config.keyboard {
        Keyboard::Text => TYPE_CLASS_TEXT,
        Keyboard::Email => TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_EMAIL_ADDRESS,
        Keyboard::Url => TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_URI,
        Keyboard::Number => TYPE_CLASS_NUMBER,
        Keyboard::Decimal => TYPE_CLASS_NUMBER | TYPE_NUMBER_FLAG_DECIMAL,
        Keyboard::Phone => TYPE_CLASS_PHONE,
    };
    let text = input & 0xF == TYPE_CLASS_TEXT;
    if text {
        if config.secure {
            input = TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_PASSWORD;
        } else {
            input |= match config.capitalization {
                Capitalization::None => 0,
                Capitalization::Characters => TYPE_TEXT_FLAG_CAP_CHARACTERS,
                Capitalization::Words => TYPE_TEXT_FLAG_CAP_WORDS,
                Capitalization::Sentences => TYPE_TEXT_FLAG_CAP_SENTENCES,
            };
            if config.autocorrect {
                input |= TYPE_TEXT_FLAG_AUTO_CORRECT;
            } else {
                input |= TYPE_TEXT_FLAG_NO_SUGGESTIONS;
                // Some keyboards ignore NO_SUGGESTIONS alone; not on email
                // or URL fields, where it would change the layout.
                if config.keyboard == Keyboard::Text {
                    input = (input & !0xFF0) | TYPE_TEXT_VARIATION_VISIBLE_PASSWORD;
                }
            }
        }
        if config.multiline {
            input |= TYPE_TEXT_FLAG_MULTI_LINE;
        }
    }
    let mut options = IME_FLAG_NO_FULLSCREEN
        | match config.submit {
            Submit::Default | Submit::Done => IME_ACTION_DONE,
            Submit::Next => IME_ACTION_NEXT,
            Submit::Search => IME_ACTION_SEARCH,
            Submit::Send => IME_ACTION_SEND,
            Submit::Go => IME_ACTION_GO,
        };
    if config.multiline && config.submit == Submit::Default {
        options |= IME_FLAG_NO_ENTER_ACTION;
    }
    if config.secure {
        options |= IME_FLAG_NO_PERSONALIZED_LEARNING;
    }
    (input, options)
}

// --- Java values ---

/// # Safety
/// `env` live; `s` null or a `java.lang.String`.
pub(super) unsafe fn from_java(env: *mut JNIEnv, s: jstring) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: guaranteed by the caller.
    unsafe {
        let f = &**env;
        let len = (f.GetStringLength.unwrap())(env, s);
        let mut units = vec![0u16; len.max(0) as usize];
        (f.GetStringRegion.unwrap())(env, s, 0, len, units.as_mut_ptr());
        String::from_utf16_lossy(&units)
    }
}

/// UTF-16 throughout: `NewStringUTF` would mangle emoji (modified UTF-8).
///
/// # Safety
/// `env` live.
pub(super) unsafe fn to_java(env: *mut JNIEnv, s: &str) -> jstring {
    let units: Vec<u16> = s.encode_utf16().collect();
    // SAFETY: guaranteed by the caller; `units` holds `len` code units.
    unsafe { ((**env).NewString.unwrap())(env, units.as_ptr(), units.len() as i32) }
}

/// # Safety
/// `env` live.
unsafe fn int_array(env: *mut JNIEnv, values: &[i32]) -> jintArray {
    // SAFETY: guaranteed by the caller; the array has room for `values`.
    unsafe {
        let f = &**env;
        let array = (f.NewIntArray.unwrap())(env, values.len() as i32);
        if !array.is_null() {
            (f.SetIntArrayRegion.unwrap())(env, array, 0, values.len() as i32, values.as_ptr());
        }
        array
    }
}

// --- Calls from Kotlin ---

/// `nativeKeyboardInset`, device pixels.
pub fn keyboard_inset(bottom: i32) {
    with_host(|host| {
        let scale = host.scale;
        host.ui.set_keyboard_inset(bottom.max(0) as f32 / scale);
    });
    super::request_frame();
}

fn selection_state(session: u64) -> Option<[i32; 4]> {
    let mut out = None;
    with_host(|host| {
        out = host.ui.with_ime_editor(session, |e| {
            let sel = e.selection();
            let (cs, ce) = e.composing().map_or((-1, -1), |c| {
                (e.to_utf16(c.start).0 as i32, e.to_utf16(c.end).0 as i32)
            });
            [
                e.to_utf16(sel.anchor).0 as i32,
                e.to_utf16(sel.focus).0 as i32,
                cs,
                ce,
            ]
        });
    });
    out
}

/// `nativeImeConfig`.
///
/// # Safety
/// `env` live.
pub unsafe fn ime_config(env: *mut JNIEnv, session: jlong) -> jintArray {
    let session = session as u64;
    let mut config = None;
    with_host(|host| {
        if host.ui.ime_session() == Some(session) {
            config = host.ui.ime_config();
        }
    });
    let (Some(config), Some(state)) = (config, selection_state(session)) else {
        return std::ptr::null_mut();
    };
    let (input, options) = editor_info(&config);
    let (start, end) = (state[0].min(state[1]), state[0].max(state[1]));
    // SAFETY: guaranteed by the caller.
    unsafe { int_array(env, &[input, options, start, end]) }
}

/// `nativeImeText`.
///
/// # Safety
/// `env` live.
pub unsafe fn ime_text(env: *mut JNIEnv, session: jlong) -> jstring {
    let mut text = None;
    with_host(|host| text = host.ui.with_ime_editor(session as u64, |e| e.text()));
    match text {
        // SAFETY: guaranteed by the caller.
        Some(text) => unsafe { to_java(env, &text) },
        None => std::ptr::null_mut(),
    }
}

/// `nativeImeState`.
///
/// # Safety
/// `env` live.
pub unsafe fn ime_state(env: *mut JNIEnv, session: jlong) -> jintArray {
    match selection_state(session as u64) {
        // SAFETY: guaranteed by the caller.
        Some(state) => unsafe { int_array(env, &state) },
        None => std::ptr::null_mut(),
    }
}

/// `nativeImeEdit`: one keyboard call, turned into an editor command.
///
/// # Safety
/// `env` live; `text` null or a `java.lang.String`.
pub unsafe fn ime_edit(
    env: *mut JNIEnv,
    session: jlong,
    op: jint,
    text: jstring,
    a: jint,
    b: jint,
) -> jboolean {
    // SAFETY: guaranteed by the caller.
    let text = unsafe { from_java(env, text) };
    let session = session as u64;
    let mut done = false;
    with_host(|host| {
        let ui = &mut host.ui;
        match op {
            ACTION => {
                done = ui.ime_action(session);
                return;
            }
            CLIPBOARD => {
                ui.set_clipboard_has_text(a != 0);
                done = true;
                return;
            }
            MENU_PASTE => {
                done = ui.ime_paste(session, text);
                return;
            }
            // Ctrl+C, Ctrl+X, Ctrl+V: the clipboard goes through the host.
            KEY if b & META_CTRL_ON != 0 => {
                let action = match a {
                    KEYCODE_C => Some(EditAction::Copy),
                    KEYCODE_X => Some(EditAction::Cut),
                    KEYCODE_V => Some(EditAction::Paste),
                    _ => None,
                };
                if let Some(action) = action {
                    done = ui.edit_action(session, action);
                    return;
                }
            }
            _ => {}
        }
        let Some(command) = ui
            .with_ime_editor(session, |e| command(e, op, text, a, b))
            .flatten()
        else {
            return;
        };
        done = ui.ime_command(session, command);
    });
    if done {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

/// Translates Android's units and conventions (text-ime.md §7: every
/// position and count is clamped into range).
fn command(
    e: &morpho_core::edit::Editor,
    op: i32,
    text: String,
    a: i32,
    b: i32,
) -> Option<Command> {
    let char_at = |utf16: i32| e.from_utf16(Utf16Idx(utf16.max(0) as usize));
    // `newCursorPosition`: > 0 counts from the end of the new text (1 = just
    // after it), <= 0 from its start.
    let cursor = |text: &str, n: i32| -> isize {
        if n > 0 {
            text.chars().count() as isize + n as isize - 1
        } else {
            n as isize
        }
    };
    Some(match op {
        COMMIT => Command::Commit {
            cursor: cursor(&text, a),
            text,
        },
        COMPOSE => Command::SetComposing {
            cursor: cursor(&text, a),
            text,
        },
        COMPOSING_REGION => Command::SetComposingRegion(char_at(a)..char_at(b)),
        FINISH_COMPOSING => Command::FinishComposing,
        DELETE_SURROUNDING => {
            // UTF-16 counts around the selection, converted to chars.
            let sel = e.selection();
            let (start, end) = (sel.start(), sel.end());
            let start16 = e.to_utf16(start).0;
            let end16 = e.to_utf16(end).0;
            let before_start = e.from_utf16(Utf16Idx(start16.saturating_sub(a.max(0) as usize)));
            let after_end = e.from_utf16(Utf16Idx(end16 + b.max(0) as usize));
            Command::DeleteSurrounding {
                before: start.0 - before_start.0.min(start.0),
                after: after_end.0.saturating_sub(end.0),
            }
        }
        DELETE_SURROUNDING_CODE_POINTS => Command::DeleteSurrounding {
            before: a.max(0) as usize,
            after: b.max(0) as usize,
        },
        SET_SELECTION => Command::SetSelection(Selection::new(char_at(a), char_at(b))),
        KEY => {
            let word = b & META_CTRL_ON != 0;
            let extend = b & META_SHIFT_ON != 0;
            let mv = |unit, direction| Command::Move {
                unit,
                direction,
                extend,
            };
            let unit = if word {
                MoveUnit::Word
            } else {
                MoveUnit::Grapheme
            };
            match a {
                KEYCODE_DEL => Command::Backspace { word },
                KEYCODE_FORWARD_DEL => Command::DeleteForward { word },
                KEYCODE_ENTER | KEYCODE_NUMPAD_ENTER => Command::InsertNewline,
                KEYCODE_DPAD_LEFT => mv(unit, Direction::Backward),
                KEYCODE_DPAD_RIGHT => mv(unit, Direction::Forward),
                KEYCODE_DPAD_UP if word => mv(MoveUnit::Paragraph, Direction::Backward),
                KEYCODE_DPAD_DOWN if word => mv(MoveUnit::Paragraph, Direction::Forward),
                KEYCODE_DPAD_UP => mv(MoveUnit::Row, Direction::Backward),
                KEYCODE_DPAD_DOWN => mv(MoveUnit::Row, Direction::Forward),
                KEYCODE_MOVE_HOME if word => mv(MoveUnit::Document, Direction::Backward),
                KEYCODE_MOVE_END if word => mv(MoveUnit::Document, Direction::Forward),
                KEYCODE_MOVE_HOME => mv(MoveUnit::Line, Direction::Backward),
                KEYCODE_MOVE_END => mv(MoveUnit::Line, Direction::Forward),
                KEYCODE_A if word => Command::SelectAll,
                KEYCODE_Z if word && extend => Command::Redo,
                KEYCODE_Z if word => Command::Undo,
                KEYCODE_Y if word => Command::Redo,
                _ => return None,
            }
        }
        BEGIN_BATCH => Command::BeginBatch,
        END_BATCH => Command::EndBatch,
        SELECT_ALL => Command::SelectAll,
        CUT => Command::Cut,
        PASTE => Command::Paste(text),
        _ => return None,
    })
}
