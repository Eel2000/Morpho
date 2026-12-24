use super::*;
use std::cell::Cell;

fn counter() -> (Rc<Cell<u32>>, impl Fn() -> u32) {
    let c = Rc::new(Cell::new(0));
    let c2 = c.clone();
    (c, move || c2.get())
}

#[test]
fn scope_runs_once_on_creation() {
    let (runs, _) = counter();
    let r = runs.clone();
    let _scope = Scope::new(move || r.set(r.get() + 1));
    assert_eq!(runs.get(), 1);
    assert_eq!(recompose(), 0);
}

#[test]
fn set_invalidates_only_readers() {
    let a = State::new(1);
    let b = State::new(10);
    let (reads_a, _) = counter();
    let (reads_b, _) = counter();
    let (ra, rb) = (reads_a.clone(), reads_b.clone());
    let _sa = Scope::new(move || {
        let _ = a.get();
        ra.set(ra.get() + 1);
    });
    let _sb = Scope::new(move || {
        let _ = b.get();
        rb.set(rb.get() + 1);
    });

    a.set(2);
    assert_eq!(recompose(), 1);
    assert_eq!((reads_a.get(), reads_b.get()), (2, 1));
}

#[test]
fn many_sets_recompose_once_per_frame() {
    let n = State::new(0);
    let (runs, _) = counter();
    let r = runs.clone();
    let _s = Scope::new(move || {
        let _ = n.get();
        r.set(r.get() + 1);
    });
    n.set(1);
    n.set(2);
    n.update(|v| *v += 1);
    assert!(has_invalid_scopes());
    assert_eq!(recompose(), 1);
    assert_eq!(runs.get(), 2);
    assert!(!has_invalid_scopes());
}

#[test]
fn scope_sees_latest_value() {
    let n = State::new(0);
    let seen = Rc::new(Cell::new(-1));
    let s2 = seen.clone();
    let _s = Scope::new(move || s2.set(n.get()));
    n.set(41);
    n.set(42);
    recompose();
    assert_eq!(seen.get(), 42);
}

#[test]
fn dependencies_are_retracked_each_run() {
    let use_a = State::new(true);
    let a = State::new(0);
    let b = State::new(0);
    let (runs, _) = counter();
    let r = runs.clone();
    let _s = Scope::new(move || {
        r.set(r.get() + 1);
        if use_a.get() {
            let _ = a.get();
        } else {
            let _ = b.get();
        }
    });

    b.set(1); // not read yet: no recomposition
    assert_eq!(recompose(), 0);

    use_a.set(false);
    recompose(); // now reads b, no longer a
    assert_eq!(runs.get(), 2);

    a.set(5); // stale dependency removed
    assert_eq!(recompose(), 0);
    b.set(2);
    assert_eq!(recompose(), 1);
}

#[test]
fn dropped_scope_stops_recomposing() {
    let n = State::new(0);
    let (runs, _) = counter();
    let r = runs.clone();
    let scope = Scope::new(move || {
        let _ = n.get();
        r.set(r.get() + 1);
    });
    drop(scope);
    n.set(1);
    assert!(!has_invalid_scopes());
    assert_eq!(recompose(), 0);
    assert_eq!(runs.get(), 1);
}

#[test]
fn frame_requester_called_when_scope_invalidated() {
    let requests = Rc::new(Cell::new(0));
    let r = requests.clone();
    set_frame_requester(move || r.set(r.get() + 1));

    let read = State::new(0);
    let unread = State::new(0);
    let _s = Scope::new(move || {
        let _ = read.get();
    });

    unread.set(1);
    assert_eq!(requests.get(), 0, "no reader, no frame");
    read.set(1);
    assert_eq!(requests.get(), 1);
}

#[test]
fn state_set_during_recompose_waits_for_next_frame() {
    let a = State::new(0);
    let b = State::new(0);
    let (b_runs, _) = counter();
    let br = b_runs.clone();
    let _sa = Scope::new(move || {
        b.set(a.get()); // writes b while recomposing
    });
    let _sb = Scope::new(move || {
        let _ = b.get();
        br.set(br.get() + 1);
    });
    assert_eq!(b_runs.get(), 1); // sb had not read b yet when sa wrote it
    a.set(7);
    assert_eq!(recompose(), 1); // only sa runs this frame
    assert!(has_invalid_scopes()); // sb waits for the next frame
    assert_eq!(recompose(), 1);
    assert_eq!(b_runs.get(), 2);
}

#[test]
fn state_is_copy_and_usable_in_closures() {
    let n = State::new(1);
    let add = move |d| n.update(|v| *v += d);
    add(2);
    add(3);
    assert_eq!(n.get(), 6);
}

#[test]
#[should_panic(expected = "disposed")]
fn using_disposed_state_panics() {
    let n = State::new(1);
    let copy = n;
    n.dispose();
    let _ = copy.get();
}

#[test]
fn reused_slot_does_not_alias_old_handle() {
    let old = State::new(1);
    old.dispose();
    let new = State::new(2);
    assert_eq!(new.get(), 2);
    let result = std::panic::catch_unwind(|| old.get());
    assert!(result.is_err(), "stale handle must not read the new value");
}

// Owners: a scope frees the state created while it ran.

#[test]
fn dropping_a_scope_frees_its_state() {
    let made: Rc<Cell<Option<State<i32>>>> = Rc::new(Cell::new(None));
    let m = made.clone();
    let scope = Scope::new(move || m.set(Some(state(5))));
    let s = made.get().unwrap();
    assert!(s.is_alive());
    let outside = State::new(1); // no scope running: nobody owns it
    drop(scope);
    assert!(!s.is_alive(), "freed with its owner");
    assert!(outside.is_alive());
}

#[test]
fn remembered_values_are_dropped_with_the_scope() {
    struct Flag(Rc<Cell<bool>>);
    impl Drop for Flag {
        fn drop(&mut self) {
            self.0.set(true);
        }
    }
    let dropped = Rc::new(Cell::new(false));
    let d = dropped.clone();
    let scope = Scope::new(move || {
        let d = d.clone();
        remember(move || Rc::new(Flag(d)));
    });
    assert!(!dropped.get());
    drop(scope);
    assert!(dropped.get());
}

// derived: cached, readers re-run only when the result changes, same frame.

#[test]
fn derived_readers_rerun_only_when_the_result_changes() {
    let n = State::new(1);
    let (runs, _) = counter();
    let r = runs.clone();
    let seen = Rc::new(Cell::new(false));
    let s = seen.clone();
    let _reader = Scope::new(move || {
        let even = derived(move || n.get() % 2 == 0);
        s.set(even.get());
        r.set(r.get() + 1);
    });
    assert_eq!((runs.get(), seen.get()), (1, false));

    n.set(3); // still odd
    recompose();
    assert_eq!(runs.get(), 1, "same result: the reader does not run");

    n.set(4);
    recompose();
    assert_eq!(
        (runs.get(), seen.get()),
        (2, true),
        "a new result, in the same frame"
    );
    assert!(!has_invalid_scopes());
}

#[test]
fn derived_of_derived_settles_in_one_frame() {
    let n = State::new(1);
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    let _reader = Scope::new(move || {
        let double = derived(move || n.get() * 2);
        let plus_one = derived(move || double.get() + 1);
        s.set(plus_one.get());
    });
    assert_eq!(seen.get(), 3);
    n.set(5);
    recompose();
    assert_eq!(seen.get(), 11);
}

#[test]
fn derived_is_freed_with_its_component() {
    let n = State::new(1);
    let made: Rc<Cell<Option<Derived<i32>>>> = Rc::new(Cell::new(None));
    let m = made.clone();
    let scope = Scope::new(move || m.set(Some(derived(move || n.get() + 1))));
    let d = made.get().unwrap();
    assert_eq!(d.get(), 2);
    drop(scope);
    n.set(10); // the derived scope is gone: nothing runs, nothing panics
    assert_eq!(recompose(), 0);
}

// Lifetimes: late writes, and state made inside `remember`.

#[test]
fn writing_to_freed_state_does_nothing() {
    let old = State::new(1);
    assert_eq!(old.try_get(), Some(1));
    old.dispose();
    let new = State::new(2); // takes the freed slot
    old.set(9);
    old.update(|_| panic!("not called"));
    assert_eq!(old.try_get(), None);
    assert_eq!(new.get(), 2, "the slot's new owner is untouched");
}

#[test]
fn freeing_a_state_inside_its_own_update_is_safe() {
    let n = State::new(1);
    n.update(|_| n.dispose());
    assert!(!n.is_alive());
}

#[test]
fn remember_may_create_state_inside_init() {
    let trigger = State::new(0);
    let seen = Rc::new(std::cell::RefCell::new(Vec::new()));
    let s = seen.clone();
    let scope = Scope::new(move || {
        trigger.get();
        let (a, b, double) = remember(|| {
            let a = state(1);
            (a, remember(|| state("b")), derived(move || a.get() * 2))
        });
        // The next call in the body keeps its own place.
        let after = state(10u8);
        s.borrow_mut().push((a, b, double, after));
    });
    trigger.set(1);
    recompose();
    let (a, b, double, after) = seen.borrow()[0];
    let again = seen.borrow()[1];
    a.set(5);
    recompose();
    assert_eq!((again.0.get(), again.1.get(), again.3.get()), (5, "b", 10));
    assert_eq!(again.2.get(), 10, "the derived value is still running");
    assert_eq!(double.get(), 10);

    drop(scope);
    assert!(!a.is_alive() && !b.is_alive() && !after.is_alive());
}

#[test]
fn remember_inside_a_key_may_create_state_inside_init() {
    let shown = State::new(true);
    let made = Rc::new(Cell::new(None));
    let m = made.clone();
    let _scope = Scope::new(move || {
        if shown.get() {
            keyed::grouped(&1, || {
                m.set(Some(remember(|| (state(1), derived(|| 2)))));
                assert_eq!(state("next").get(), "next");
            });
        }
    });
    let (n, two) = made.get().unwrap();
    shown.set(true);
    recompose();
    assert_eq!((n.get(), two.get()), (1, 2));
    shown.set(false);
    recompose();
    assert!(!n.is_alive(), "freed with its key");
}

// Run order: parents first, each derived just before its owner.

#[test]
fn a_derived_runs_just_before_the_scope_that_made_it() {
    let n = State::new(1);
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (l1, l2) = (log.clone(), log.clone());
    let _parent = Scope::new(move || {
        n.get();
        l1.borrow_mut().push("parent");
    });
    let l3 = l2.clone();
    let _child = Scope::new(move || {
        let (l2, l3) = (l2.clone(), l3.clone());
        let doubled = remember(move || {
            derived(move || {
                l2.borrow_mut().push("derived");
                n.get() * 2
            })
        });
        doubled.get();
        l3.borrow_mut().push("child");
    });
    log.borrow_mut().clear();
    n.set(2);
    recompose();
    assert_eq!(*log.borrow(), ["parent", "derived", "child"]);
}

#[test]
fn chained_derived_values_settle_in_one_pass() {
    let n = State::new(1);
    let seen = Rc::new(Cell::new(0));
    let s = seen.clone();
    let _scope = Scope::new(move || {
        let a = remember(|| derived(move || n.get() + 1));
        let b = remember(|| derived(move || a.get() * 10));
        s.set(b.get());
    });
    n.set(4);
    recompose();
    assert_eq!(seen.get(), 50);
    assert!(!has_invalid_scopes());
}

#[test]
fn an_idle_pass_runs_nothing() {
    let scopes: Vec<_> = (0..1000).map(|_| Scope::new(|| {})).collect();
    assert!(!has_invalid_scopes());
    assert_eq!(recompose(), 0);
    drop(scopes);
}
