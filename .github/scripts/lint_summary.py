"""Summarises `cargo clippy --message-format=json`: warnings per lint, then
every location of the lints worth reading one by one. Temporary, for the
code review (review/m4-code-review)."""

import collections
import json
import sys

DETAIL = {
    "elided_lifetimes_in_paths", "unused_extern_crates", "clippy::redundant_clone", "clippy::needless_collect",
    "clippy::undocumented_unsafe_blocks", "clippy::missing_safety_doc", "unsafe_op_in_unsafe_fn",
    "clippy::unwrap_used", "clippy::expect_used", "missing_docs", "clippy::missing_panics_doc",
    "clippy::missing_errors_doc", "clippy::cast_possible_truncation", "clippy::cast_sign_loss",
    "clippy::large_futures", "clippy::future_not_send", "clippy::significant_drop_tightening",
    "clippy::mutex_atomic", "clippy::rc_buffer", "clippy::needless_pass_by_value",
    "clippy::must_use_candidate", "clippy::return_self_not_must_use", "unreachable_pub",
    "clippy::debug_assert_with_mut_call", "clippy::dbg_macro", "clippy::todo",
    "clippy::fallible_impl_from", "clippy::mem_forget", "clippy::ptr_as_ptr",
    "clippy::cast_ptr_alignment", "clippy::borrow_as_ptr", "clippy::transmute_ptr_to_ptr",
    "clippy::match_same_arms", "clippy::redundant_clone", "clippy::unnecessary_wraps",
    "clippy::unused_self", "clippy::large_types_passed_by_value", "clippy::trivially_copy_pass_by_ref",
    "clippy::float_cmp", "clippy::suboptimal_flops", "clippy::imprecise_flops",
}

counts = collections.Counter()
seen = set()
locations = collections.defaultdict(list)
for line in open(sys.argv[1], encoding="utf-8"):
    try:
        message = json.loads(line)
    except ValueError:
        continue
    if message.get("reason") != "compiler-message":
        continue
    m = message["message"]
    if m["level"] not in ("warning", "error") or not m.get("code"):
        continue
    code = m["code"]["code"]
    span = next((s for s in m["spans"] if s["is_primary"]), None)
    if span is None:
        continue
    where = f'{span["file_name"]}:{span["line_start"]}'
    key = (code, where)
    if key in seen:
        continue
    seen.add(key)
    test = "/tests/" in where or "_tests.rs" in where or "tests.rs" in where
    counts[code] += 1
    if code in DETAIL and not test:
        locations[code].append(f'{where}: {m["message"]}')

docs = collections.Counter(w.split("/src/")[0] for w in locations.get("missing_docs", []))
print("== missing_docs per crate (outside tests)")
for crate, n in docs.most_common():
    print(f"{n:6} {crate}")
print("== Warnings per lint (all crates, tests included)")
for code, n in counts.most_common():
    print(f"{n:6} {code}")
for code in sorted(locations):
    print(f"\n== {code} ({len(locations[code])} outside tests)")
    for where in locations[code][:400]:
        print("  " + where)
