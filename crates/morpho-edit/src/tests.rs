use std::rc::Rc;
use std::time::{Duration, Instant};

use unicode_segmentation::UnicodeSegmentation;

use super::*;

const KB: ChangeOrigin = ChangeOrigin::Keyboard;
const GESTURE: ChangeOrigin = ChangeOrigin::Gesture;

/// Emoji, ZWJ sequences, flags, combining marks, CJK, right-to-left and Indic
/// text, mixed.
const CORPUS: &[&str] = &[
    "",
    "abc",
    "e\u{301}te\u{301}",
    "👍🏽 ok",
    "🇫🇷🇨🇩",
    "👨‍👩‍👧 family",
    "❤️",
    "東京タワー",
    "مرحبا بالعالم",
    "नमस्ते दुनिया",
    "a👍🏽b🇫🇷c👨‍👩‍👧d東e",
    "한국어 텍스트",
];

fn editor(text: &str) -> Editor {
    Editor::with_text(FieldConfig::default(), text)
}

fn multiline(text: &str) -> Editor {
    Editor::with_text(
        FieldConfig {
            multiline: true,
            ..FieldConfig::default()
        },
        text,
    )
}

fn caret(e: &Editor) -> usize {
    let sel = e.selection();
    assert!(sel.is_collapsed(), "expected a caret, got {sel:?}");
    sel.focus.0
}

fn set_caret(e: &mut Editor, pos: usize) {
    e.apply(
        Command::SetSelection(Selection::caret(CharIdx(pos))),
        GESTURE,
    );
}

/// Grapheme boundaries in chars, from unicode-segmentation on a `&str`.
fn boundaries(s: &str) -> Vec<usize> {
    let mut out: Vec<usize> = s
        .grapheme_indices(true)
        .map(|(b, _)| s[..b].chars().count())
        .collect();
    out.push(s.chars().count());
    out
}

// --- Units ---

#[test]
fn conversions_agree_with_str_on_the_corpus() {
    for s in CORPUS {
        let e = editor(s);
        for (i, (byte, _)) in s.char_indices().chain([(s.len(), ' ')]).enumerate() {
            let utf16 = s[..byte].encode_utf16().count();
            assert_eq!(e.to_utf16(CharIdx(i)), Utf16Idx(utf16), "{s:?} char {i}");
            assert_eq!(
                e.from_utf16(Utf16Idx(utf16)),
                CharIdx(i),
                "{s:?} utf16 {utf16}"
            );
            assert_eq!(e.to_byte(CharIdx(i)), ByteIdx(byte), "{s:?} char {i}");
            assert_eq!(e.from_byte(ByteIdx(byte)), CharIdx(i), "{s:?} byte {byte}");
        }
        assert_eq!(e.len_utf16(), Utf16Idx(s.encode_utf16().count()));
    }
}

#[test]
fn a_utf16_position_inside_a_surrogate_pair_snaps_to_the_char_start() {
    let e = editor("a😀b");
    assert_eq!(e.from_utf16(Utf16Idx(2)), CharIdx(1));
    assert_eq!(e.from_utf16(Utf16Idx(3)), CharIdx(2));
}

#[test]
fn positions_past_the_end_clamp() {
    let e = editor("héllo");
    assert_eq!(e.from_utf16(Utf16Idx(99)), CharIdx(5));
    assert_eq!(e.to_utf16(CharIdx(99)), Utf16Idx(5));
    assert_eq!(e.from_byte(ByteIdx(99)), CharIdx(5));
    assert_eq!(e.slice(CharIdx(3)..CharIdx(99)), "lo");
}

#[test]
fn grapheme_steps_match_unicode_segmentation() {
    for s in CORPUS {
        let e = editor(s);
        let bounds = boundaries(s);
        for w in bounds.windows(2) {
            assert_eq!(
                e.next_grapheme(CharIdx(w[0])),
                CharIdx(w[1]),
                "{s:?} next {}",
                w[0]
            );
            assert_eq!(
                e.prev_grapheme(CharIdx(w[1])),
                CharIdx(w[0]),
                "{s:?} prev {}",
                w[1]
            );
        }
        for i in 0..=s.chars().count() {
            assert_eq!(
                e.is_grapheme_boundary(CharIdx(i)),
                bounds.contains(&i),
                "{s:?} {i}"
            );
        }
    }
}

#[test]
fn grapheme_steps_work_across_rope_chunks() {
    // Long enough for several rope chunks, with clusters straddling them.
    let s: String = (0..400)
        .map(|i| ["ab", "👨‍👩‍👧", "e\u{301}", "🇫🇷"][i % 4])
        .collect();
    let e = editor(&s);
    let bounds = boundaries(&s);
    let mut pos = 0;
    for &b in &bounds[1..] {
        pos = e.next_grapheme(CharIdx(pos)).0;
        assert_eq!(pos, b);
    }
    for &b in bounds.iter().rev().skip(1) {
        pos = e.prev_grapheme(CharIdx(pos)).0;
        assert_eq!(pos, b);
    }
}

// --- Typing and composing ---

#[test]
fn commit_inserts_at_the_caret() {
    let mut e = editor("");
    e.apply(Command::commit("Hello"), KB);
    e.apply(Command::commit(" world"), KB);
    assert_eq!(e.text(), "Hello world");
    assert_eq!(caret(&e), 11);
    set_caret(&mut e, 5);
    e.apply(Command::commit(","), KB);
    assert_eq!(e.text(), "Hello, world");
    assert_eq!(caret(&e), 6);
}

#[test]
fn commit_replaces_the_selection() {
    let mut e = editor("Hello world");
    e.apply(
        Command::SetSelection(Selection::new(CharIdx(6), CharIdx(11))),
        GESTURE,
    );
    e.apply(Command::commit("there"), KB);
    assert_eq!(e.text(), "Hello there");
}

#[test]
fn composing_text_is_in_the_text_and_marked() {
    let mut e = editor("I ");
    e.apply(Command::compose("he"), KB);
    e.apply(Command::compose("hel"), KB);
    assert_eq!(e.text(), "I hel");
    assert_eq!(e.composing(), Some(CharIdx(2)..CharIdx(5)));
    assert!(e.is_composing());
    e.apply(Command::commit("help "), KB);
    assert_eq!(e.text(), "I help ");
    assert_eq!(e.composing(), None);
    assert_eq!(caret(&e), 7);
}

#[test]
fn the_cursor_of_a_command_is_relative_to_the_sent_text() {
    let mut e = editor("ab");
    set_caret(&mut e, 1);
    e.apply(
        Command::Commit {
            text: "XYZ".into(),
            cursor: 0,
        },
        KB,
    );
    assert_eq!(e.text(), "aXYZb");
    assert_eq!(caret(&e), 1);
    e.apply(
        Command::Commit {
            text: "".into(),
            cursor: -99,
        },
        KB,
    );
    assert_eq!(caret(&e), 0);
    e.apply(
        Command::Commit {
            text: "".into(),
            cursor: 99,
        },
        KB,
    );
    assert_eq!(caret(&e), 5);
}

#[test]
fn composing_an_empty_string_ends_the_composition() {
    let mut e = editor("ab");
    e.apply(Command::compose("c"), KB);
    e.apply(Command::compose(""), KB);
    assert_eq!(e.text(), "ab");
    assert!(!e.is_composing());
}

#[test]
fn set_composing_region_rewrites_an_existing_word() {
    let mut e = editor("teh cat");
    e.apply(Command::SetComposingRegion(CharIdx(0)..CharIdx(3)), KB);
    assert_eq!(e.composing(), Some(CharIdx(0)..CharIdx(3)));
    e.apply(Command::commit("the"), KB);
    assert_eq!(e.text(), "the cat");
    assert_eq!(caret(&e), 3);
    // Reversed and out-of-range regions clamp.
    e.apply(Command::SetComposingRegion(CharIdx(99)..CharIdx(4)), KB);
    assert_eq!(e.composing(), Some(CharIdx(4)..CharIdx(7)));
    e.apply(Command::SetComposingRegion(CharIdx(2)..CharIdx(2)), KB);
    assert!(!e.is_composing());
}

#[test]
fn finish_composing_keeps_the_text() {
    let mut e = editor("");
    e.apply(Command::compose("東京"), KB);
    e.apply(Command::FinishComposing, KB);
    assert_eq!(e.text(), "東京");
    assert!(!e.is_composing());
}

#[test]
fn edits_before_the_composing_range_shift_it() {
    let mut e = editor("ab ");
    e.apply(Command::compose("cd"), KB);
    e.apply(
        Command::Replace {
            range: CharIdx(0)..CharIdx(2),
            text: "XYZ".into(),
        },
        KB,
    );
    assert_eq!(e.text(), "XYZ cd");
    assert_eq!(e.composing(), Some(CharIdx(4)..CharIdx(6)));
    e.apply(
        Command::Replace {
            range: CharIdx(4)..CharIdx(5),
            text: "".into(),
        },
        KB,
    );
    assert_eq!(
        e.composing(),
        None,
        "an edit overlapping the composition ends it"
    );
}

#[test]
fn replace_keeps_a_caret_after_the_range_in_place() {
    let mut e = editor("teh cat");
    e.apply(
        Command::Replace {
            range: CharIdx(0)..CharIdx(3),
            text: "the".into(),
        },
        KB,
    );
    assert_eq!(e.text(), "the cat");
    assert_eq!(caret(&e), 7);
}

// --- Deleting ---

#[test]
fn backspace_deletes_a_whole_grapheme() {
    for (text, after) in [
        ("a👨‍👩‍👧", "a"),
        ("a🇫🇷", "a"),
        ("a👍🏽", "a"),
        ("ae\u{301}", "a"),
        ("a❤️", "a"),
        ("abc", "ab"),
    ] {
        let mut e = editor(text);
        e.apply(Command::Backspace { word: false }, GESTURE);
        assert_eq!(e.text(), after, "{text:?}");
    }
}

#[test]
fn delete_forward_deletes_a_whole_grapheme() {
    let mut e = editor("👨‍👩‍👧x");
    set_caret(&mut e, 0);
    e.apply(Command::DeleteForward { word: false }, GESTURE);
    assert_eq!(e.text(), "x");
    assert_eq!(caret(&e), 0);
}

#[test]
fn backspace_deletes_the_selection() {
    let mut e = editor("Hello world");
    e.apply(
        Command::SetSelection(Selection::new(CharIdx(11), CharIdx(5))),
        GESTURE,
    );
    e.apply(Command::Backspace { word: false }, GESTURE);
    assert_eq!(e.text(), "Hello");
    assert_eq!(caret(&e), 5);
}

#[test]
fn word_deletion() {
    let mut e = editor("one two  three");
    e.apply(Command::Backspace { word: true }, GESTURE);
    assert_eq!(e.text(), "one two  ");
    e.apply(Command::Backspace { word: true }, GESTURE);
    assert_eq!(e.text(), "one ");
    set_caret(&mut e, 0);
    e.apply(Command::DeleteForward { word: true }, GESTURE);
    assert_eq!(e.text(), " ");
    // Backspace at the start does nothing.
    let rev = e.revision();
    e.apply(Command::Backspace { word: true }, GESTURE);
    assert_eq!(e.revision(), rev);
}

#[test]
fn delete_surrounding_counts_chars_and_clamps() {
    let mut e = editor("abcdef");
    set_caret(&mut e, 3);
    e.apply(
        Command::DeleteSurrounding {
            before: 1,
            after: 2,
        },
        KB,
    );
    assert_eq!(e.text(), "abf");
    assert_eq!(caret(&e), 2);
    e.apply(
        Command::DeleteSurrounding {
            before: usize::MAX,
            after: usize::MAX,
        },
        KB,
    );
    assert_eq!(e.text(), "");
    assert_eq!(caret(&e), 0);
}

#[test]
fn delete_surrounding_may_split_a_cluster() {
    // Keyboards (Korean, some Indic) delete by char inside a cluster.
    let mut e = editor("e\u{301}");
    e.apply(
        Command::DeleteSurrounding {
            before: 1,
            after: 0,
        },
        KB,
    );
    assert_eq!(e.text(), "e");
}

// --- Newlines and submit ---

#[test]
fn single_line_fields_turn_newlines_into_spaces_and_submit_on_enter() {
    let mut e = editor("");
    e.apply(Command::commit("a\nb\r\nc"), KB);
    assert_eq!(e.text(), "a b c");
    let applied = e.apply(Command::InsertNewline, KB);
    assert!(applied.submit);
    assert_eq!(e.text(), "a b c");
    e.apply(Command::Paste("x\ry".into()), GESTURE);
    assert_eq!(e.text(), "a b cx y");
}

#[test]
fn multiline_fields_insert_newlines() {
    let mut e = multiline("ab");
    set_caret(&mut e, 1);
    let applied = e.apply(Command::InsertNewline, KB);
    assert!(!applied.submit);
    assert_eq!(e.text(), "a\nb");
    assert_eq!(caret(&e), 2);
    e.apply(Command::commit("\r\n"), KB);
    assert_eq!(e.text(), "a\n\nb");
}

// --- Moving ---

fn mv(e: &mut Editor, unit: MoveUnit, direction: Direction, extend: bool) {
    e.apply(
        Command::Move {
            unit,
            direction,
            extend,
        },
        GESTURE,
    );
}

#[test]
fn moving_by_grapheme_skips_clusters_and_collapses_selections() {
    let mut e = editor("a👨‍👩‍👧b");
    set_caret(&mut e, 1);
    mv(&mut e, MoveUnit::Grapheme, Direction::Forward, false);
    assert_eq!(caret(&e), 6);
    mv(&mut e, MoveUnit::Grapheme, Direction::Backward, true);
    assert_eq!(e.selection(), Selection::new(CharIdx(6), CharIdx(1)));
    mv(&mut e, MoveUnit::Grapheme, Direction::Forward, false);
    assert_eq!(caret(&e), 6, "an arrow collapses a selection to its end");
    e.apply(Command::SelectAll, GESTURE);
    mv(&mut e, MoveUnit::Grapheme, Direction::Backward, false);
    assert_eq!(caret(&e), 0);
}

#[test]
fn moving_by_word() {
    let mut e = editor("one two, three");
    set_caret(&mut e, 0);
    mv(&mut e, MoveUnit::Word, Direction::Forward, false);
    assert_eq!(caret(&e), 3);
    mv(&mut e, MoveUnit::Word, Direction::Forward, false);
    assert_eq!(caret(&e), 7);
    mv(&mut e, MoveUnit::Word, Direction::Forward, false);
    assert_eq!(caret(&e), 8, "punctuation is its own stop");
    mv(&mut e, MoveUnit::Word, Direction::Forward, false);
    assert_eq!(caret(&e), 14);
    mv(&mut e, MoveUnit::Word, Direction::Backward, false);
    assert_eq!(caret(&e), 9);
    mv(&mut e, MoveUnit::Word, Direction::Backward, true);
    assert_eq!(e.selection(), Selection::new(CharIdx(9), CharIdx(7)));
}

#[test]
fn moving_by_line_paragraph_and_document() {
    let mut e = multiline("first line\nsecond\nthird");
    set_caret(&mut e, 14);
    mv(&mut e, MoveUnit::Line, Direction::Backward, false);
    assert_eq!(caret(&e), 11);
    mv(&mut e, MoveUnit::Line, Direction::Forward, false);
    assert_eq!(caret(&e), 17);
    mv(&mut e, MoveUnit::Paragraph, Direction::Forward, false);
    assert_eq!(caret(&e), 23, "at a paragraph end, on to the next one");
    mv(&mut e, MoveUnit::Paragraph, Direction::Backward, false);
    assert_eq!(caret(&e), 18);
    mv(&mut e, MoveUnit::Paragraph, Direction::Backward, false);
    assert_eq!(caret(&e), 11);
    mv(&mut e, MoveUnit::Document, Direction::Forward, true);
    assert_eq!(e.selection(), Selection::new(CharIdx(11), CharIdx(23)));
    mv(&mut e, MoveUnit::Document, Direction::Backward, false);
    assert_eq!(caret(&e), 0);
}

#[test]
fn word_moves_cross_newlines() {
    let mut e = multiline("ab\ncd");
    set_caret(&mut e, 3);
    mv(&mut e, MoveUnit::Word, Direction::Backward, false);
    assert_eq!(caret(&e), 2);
    mv(&mut e, MoveUnit::Word, Direction::Forward, false);
    assert_eq!(caret(&e), 3);
}

#[test]
fn moving_ends_composition() {
    let mut e = editor("");
    e.apply(Command::compose("abc"), KB);
    mv(&mut e, MoveUnit::Grapheme, Direction::Backward, false);
    assert!(!e.is_composing());
    assert_eq!(e.text(), "abc");
}

#[test]
fn out_of_range_selection_clamps() {
    let mut e = editor("abc");
    e.apply(
        Command::SetSelection(Selection::new(CharIdx(99), CharIdx(1))),
        KB,
    );
    assert_eq!(e.selection(), Selection::new(CharIdx(3), CharIdx(1)));
}

// --- Clipboard ---

#[test]
fn cut_copy_paste() {
    let mut e = editor("Hello world");
    assert_eq!(
        e.apply(Command::Copy, GESTURE).copied,
        None,
        "nothing selected"
    );
    e.apply(
        Command::SetSelection(Selection::new(CharIdx(0), CharIdx(5))),
        GESTURE,
    );
    assert_eq!(
        e.apply(Command::Copy, GESTURE).copied.as_deref(),
        Some("Hello")
    );
    assert_eq!(e.text(), "Hello world");
    let cut = e.apply(Command::Cut, GESTURE);
    assert_eq!(cut.copied.as_deref(), Some("Hello"));
    assert_eq!(e.text(), " world");
    mv(&mut e, MoveUnit::Document, Direction::Forward, false);
    e.apply(Command::Paste("Hello".into()), GESTURE);
    assert_eq!(e.text(), " worldHello");
    assert_eq!(caret(&e), 11);
}

// --- Filters and limits ---

fn digits() -> FieldConfig {
    FieldConfig {
        filter: Some(Rc::new(|s: &str| {
            s.chars().filter(char::is_ascii_digit).collect()
        })),
        ..FieldConfig::default()
    }
}

#[test]
fn filters_apply_to_committed_text_and_ask_for_a_restart() {
    let mut e = Editor::new(digits());
    e.apply(Command::commit("12"), KB);
    assert!(!e.take_update().unwrap().needs_restart());
    e.apply(Command::commit("a3b"), KB);
    assert_eq!(e.text(), "123");
    assert_eq!(caret(&e), 3, "the caret follows the filtered text");
    let update = e.take_update().unwrap();
    assert_eq!(update.origin, ChangeOrigin::Filter);
    assert!(update.needs_restart());
}

#[test]
fn filters_wait_for_the_composition_to_end() {
    let mut e = Editor::new(digits());
    e.apply(Command::compose("4x"), KB);
    assert_eq!(e.text(), "4x", "composing text is not filtered");
    e.apply(Command::FinishComposing, KB);
    assert_eq!(e.text(), "4");
    assert_eq!(caret(&e), 1);
    assert!(e.take_update().unwrap().needs_restart());
}

#[test]
fn the_length_limit_counts_graphemes_and_waits_for_commit() {
    let mut e = Editor::new(FieldConfig {
        max_length: Some(3),
        ..FieldConfig::default()
    });
    e.apply(Command::commit("👨‍👩‍👧🇫🇷"), KB);
    assert_eq!(e.text(), "👨‍👩‍👧🇫🇷", "two clusters fit in three");
    e.apply(Command::commit("abc"), KB);
    assert_eq!(e.text(), "👨‍👩‍👧🇫🇷a");
    e.apply(Command::commit("z"), KB);
    assert_eq!(e.text(), "👨‍👩‍👧🇫🇷a");

    // A Japanese user composes past the limit before converting.
    let mut e = Editor::new(FieldConfig {
        max_length: Some(2),
        ..FieldConfig::default()
    });
    e.apply(Command::compose("とうきょう"), KB);
    assert_eq!(e.text(), "とうきょう");
    e.apply(Command::commit("東京"), KB);
    assert_eq!(e.text(), "東京");
    assert!(!e.take_update().unwrap().needs_restart());
}

// --- Undo ---

#[test]
fn typing_within_a_second_is_one_undo_step() {
    let t0 = Instant::now();
    let mut e = editor("");
    for (i, c) in ["a", "b", "c"].into_iter().enumerate() {
        e.apply_at(
            Command::commit(c),
            KB,
            t0 + Duration::from_millis(300 * i as u64),
        );
    }
    e.apply_at(Command::commit("d"), KB, t0 + Duration::from_millis(2000));
    assert_eq!(e.text(), "abcd");
    e.apply(Command::Undo, GESTURE);
    assert_eq!(e.text(), "abc");
    e.apply(Command::Undo, GESTURE);
    assert_eq!(e.text(), "");
    assert!(e.apply(Command::Undo, GESTURE).rejected);
    e.apply(Command::Redo, GESTURE);
    assert_eq!(e.text(), "abc");
    e.apply(Command::Redo, GESTURE);
    assert_eq!(e.text(), "abcd");
}

#[test]
fn a_composed_word_is_one_undo_step_however_long_it_takes() {
    let t0 = Instant::now();
    let mut e = editor("x ");
    e.apply_at(Command::commit("y "), KB, t0 - Duration::from_secs(10));
    for (i, s) in ["t", "to", "tok", "toky", "tokyo"].into_iter().enumerate() {
        e.apply_at(
            Command::compose(s),
            KB,
            t0 + Duration::from_secs(2 * i as u64),
        );
    }
    e.apply_at(Command::commit("Tokyo"), KB, t0 + Duration::from_secs(20));
    assert_eq!(e.text(), "x y Tokyo");
    e.apply(Command::Undo, GESTURE);
    assert_eq!(e.text(), "x y ");
    assert!(!e.is_composing());
}

#[test]
fn moving_the_caret_splits_undo_steps() {
    let t0 = Instant::now();
    let mut e = editor("");
    e.apply_at(Command::commit("ab"), KB, t0);
    set_caret(&mut e, 0);
    e.apply_at(Command::commit("c"), KB, t0);
    e.apply(Command::Undo, GESTURE);
    assert_eq!(e.text(), "ab");
}

#[test]
fn deletions_merge_but_not_with_typing() {
    let t0 = Instant::now();
    let mut e = editor("");
    e.apply_at(Command::commit("abc"), KB, t0);
    e.apply_at(Command::Backspace { word: false }, KB, t0);
    e.apply_at(Command::Backspace { word: false }, KB, t0);
    e.apply(Command::Undo, GESTURE);
    assert_eq!(e.text(), "abc");
    assert_eq!(caret(&e), 3);
}

#[test]
fn a_new_edit_clears_redo() {
    let mut e = editor("");
    e.apply(Command::commit("a"), KB);
    e.apply(Command::Undo, GESTURE);
    assert!(e.can_redo());
    e.set_text("from the app");
    assert!(!e.can_redo());
    assert!(e.can_undo());
}

#[test]
fn undo_is_rejected_during_a_batch() {
    let mut e = editor("");
    e.apply(Command::commit("a"), KB);
    e.apply(Command::BeginBatch, KB);
    assert!(e.apply(Command::Undo, KB).rejected);
    e.apply(Command::EndBatch, KB);
    assert!(!e.apply(Command::Undo, KB).rejected);
    assert_eq!(e.text(), "");
}

// --- Keyboard notifications ---

#[test]
fn keyboard_changes_never_ask_for_a_restart() {
    let mut e = editor("");
    let rev = e.revision();
    e.apply(Command::compose("he"), KB);
    let update = e.take_update().unwrap();
    assert_eq!(update.origin, ChangeOrigin::Keyboard);
    assert!(!update.needs_restart());
    assert_eq!(update.revision, rev + 1);
    assert_eq!(e.take_update(), None, "taken once");
}

#[test]
fn app_changes_finish_composition_and_ask_for_a_restart() {
    let mut e = editor("");
    e.apply(Command::compose("draft"), KB);
    e.take_update();
    e.set_text("");
    assert_eq!(e.text(), "");
    assert!(!e.is_composing());
    assert!(e.take_update().unwrap().needs_restart());
    e.set_text("hi\nthere");
    assert_eq!(e.text(), "hi there");
    assert_eq!(caret(&e), 8);
}

#[test]
fn a_batch_sends_one_update_with_the_strongest_origin() {
    let mut e = editor("");
    e.apply(Command::BeginBatch, KB);
    e.apply(Command::BeginBatch, KB);
    e.apply(Command::commit("a"), KB);
    e.apply(Command::SelectAll, GESTURE);
    e.apply(Command::EndBatch, KB);
    assert_eq!(e.take_update(), None, "still inside the outer batch");
    e.apply(Command::commit("b"), KB);
    e.apply(Command::EndBatch, KB);
    let update = e.take_update().unwrap();
    assert_eq!(update.origin, ChangeOrigin::Gesture);
    assert_eq!(update.revision, e.revision());
    // An unbalanced EndBatch does not underflow.
    e.apply(Command::EndBatch, KB);
    e.apply(Command::commit("c"), KB);
    assert!(e.take_update().is_some());
}

#[test]
fn commands_that_change_nothing_leave_the_revision() {
    let mut e = editor("abc");
    let rev = e.revision();
    for cmd in [
        Command::FinishComposing,
        Command::commit(""),
        Command::DeleteForward { word: false },
        Command::Move {
            unit: MoveUnit::Document,
            direction: Direction::Forward,
            extend: false,
        },
        Command::Copy,
        Command::Cut,
        Command::Redo,
    ] {
        assert!(!e.apply(cmd.clone(), KB).changed, "{cmd:?}");
    }
    assert_eq!(e.revision(), rev);
    assert_eq!(e.take_update(), None);
}

// --- Random command sequences ---

/// A small deterministic generator, so a failure reproduces from the seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pos(&mut self) -> CharIdx {
        // Mostly in range, sometimes far out.
        CharIdx(if self.below(8) == 0 {
            usize::MAX - self.below(3)
        } else {
            self.below(40)
        })
    }

    fn text(&mut self) -> String {
        const PIECES: &[&str] = &[
            "a",
            "é",
            "\u{301}",
            "👨‍👩‍👧",
            "🇫🇷",
            "東",
            "\n",
            "\r",
            " ",
            "7",
            "مر",
        ];
        (0..self.below(4))
            .map(|_| PIECES[self.below(PIECES.len())])
            .collect()
    }

    fn command(&mut self) -> Command {
        let cursor = self.below(9) as isize - 4;
        match self.below(20) {
            0 | 1 => Command::SetComposing {
                text: self.text(),
                cursor,
            },
            2 | 3 => Command::Commit {
                text: self.text(),
                cursor,
            },
            4 => Command::SetComposingRegion(self.pos()..self.pos()),
            5 => Command::FinishComposing,
            6 => Command::Replace {
                range: self.pos()..self.pos(),
                text: self.text(),
            },
            7 => Command::DeleteSurrounding {
                before: self.pos().0,
                after: self.pos().0,
            },
            8 => Command::SetSelection(Selection::new(self.pos(), self.pos())),
            9 => Command::Backspace {
                word: self.below(2) == 0,
            },
            10 => Command::DeleteForward {
                word: self.below(2) == 0,
            },
            11 => Command::InsertNewline,
            12 => Command::Move {
                unit: [
                    MoveUnit::Grapheme,
                    MoveUnit::Word,
                    MoveUnit::Line,
                    MoveUnit::Paragraph,
                    MoveUnit::Document,
                ][self.below(5)],
                direction: [Direction::Backward, Direction::Forward][self.below(2)],
                extend: self.below(2) == 0,
            },
            13 => [Command::SelectAll, Command::Cut, Command::Copy][self.below(3)].clone(),
            14 => Command::Paste(self.text()),
            15 => Command::Undo,
            16 => Command::Redo,
            17 => Command::BeginBatch,
            18 => Command::EndBatch,
            _ => Command::SetText(self.text()),
        }
    }
}

#[test]
fn random_command_sequences_keep_the_invariants() {
    let configs = [
        FieldConfig::default(),
        FieldConfig {
            multiline: true,
            ..FieldConfig::default()
        },
        FieldConfig {
            max_length: Some(5),
            ..digits()
        },
    ];
    for seed in 1..=60u64 {
        for config in &configs {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut e = Editor::new(config.clone());
            let origins = [KB, GESTURE, ChangeOrigin::App];
            let mut last_revision = e.revision();
            for step in 0..300 {
                let cmd = rng.command();
                let origin = origins[rng.below(3)];
                let applied = e.apply(cmd.clone(), origin);
                // Invariants are asserted inside `apply` in debug builds;
                // these hold in every build.
                let len = e.len_chars();
                let sel = e.selection();
                assert!(
                    sel.anchor.0 <= len && sel.focus.0 <= len,
                    "seed {seed} step {step} {cmd:?}"
                );
                if let Some(c) = e.composing() {
                    assert!(c.start < c.end && c.end.0 <= len);
                }
                assert_eq!(applied.changed, e.revision() > last_revision);
                assert!(e.revision() >= last_revision);
                last_revision = e.revision();
                if !config.multiline {
                    assert!(!e.text().contains('\n'));
                }
                let _ = e.take_update();
            }
        }
    }
}

#[test]
fn a_new_composing_region_is_clamped_after_the_old_one_is_filtered() {
    // Found by the random run: ending the old composition shortens the text.
    let mut e = Editor::new(digits());
    e.apply(Command::compose("4xyz"), KB);
    e.apply(Command::SetComposingRegion(CharIdx(0)..CharIdx(4)), KB);
    assert_eq!(e.text(), "4");
    assert_eq!(e.composing(), Some(CharIdx(0)..CharIdx(1)));
}

#[test]
fn word_at_finds_the_segment_for_a_double_tap() {
    let e = multiline("Milk and  eggs\nnext");
    let at = |p| {
        let r = e.word_at(CharIdx(p));
        (r.start.0, r.end.0)
    };
    assert_eq!(at(0), (0, 4));
    assert_eq!(at(3), (0, 4));
    assert_eq!(at(4), (4, 5), "the space after Milk");
    assert_eq!(at(9), (8, 10), "a run of spaces");
    assert_eq!(at(14), (10, 14), "the paragraph end takes the word before");
    assert_eq!(at(15), (15, 19));
    assert_eq!(at(99), (15, 19), "clamped");
    let empty = Editor::with_text(FieldConfig::default(), "");
    assert_eq!(empty.word_at(CharIdx(0)), CharIdx(0)..CharIdx(0));
}

#[test]
fn replacing_a_word_with_itself_keeps_the_caret_inside_it() {
    let mut e = editor("buy milk");
    e.apply(
        Command::SetSelection(Selection::caret(CharIdx(6))),
        ChangeOrigin::Gesture,
    );
    let applied = e.apply(
        Command::Replace {
            range: CharIdx(4)..CharIdx(8),
            text: "milk".into(),
        },
        KB,
    );
    assert!(!applied.changed);
    assert_eq!(e.text(), "buy milk");
    assert_eq!(e.selection(), Selection::caret(CharIdx(6)));
}

#[test]
fn rows_without_a_layout_keep_the_column_of_the_hard_line() {
    let mut e = multiline("abcdef\nab\nabcdef");
    e.apply(
        Command::SetSelection(Selection::caret(CharIdx(5))),
        ChangeOrigin::Gesture,
    );
    let row = |e: &mut Editor, direction| {
        e.apply(
            Command::Move {
                unit: MoveUnit::Row,
                direction,
                extend: false,
            },
            ChangeOrigin::Keyboard,
        );
        e.selection().focus.0
    };
    assert_eq!(row(&mut e, Direction::Forward), 9);
    assert_eq!(row(&mut e, Direction::Forward), 12);
    assert_eq!(row(&mut e, Direction::Forward), 16);
    assert_eq!(row(&mut e, Direction::Backward), 9);
    assert_eq!(row(&mut e, Direction::Backward), 2);
    assert_eq!(row(&mut e, Direction::Backward), 0);
}

#[test]
fn undo_from_the_keyboard_restarts_it() {
    let mut e = editor("");
    e.apply(Command::commit("hi"), ChangeOrigin::Keyboard);
    e.take_update();
    e.apply(Command::Undo, ChangeOrigin::Keyboard);
    assert_eq!(e.text(), "");
    assert!(e.take_update().unwrap().needs_restart());
}
