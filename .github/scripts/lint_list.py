"""Lists every warning of the given lints, from clippy's JSON or its human
output. Temporary (docs/m4-public-docs)."""
import json, re, sys
path, lints = sys.argv[1], set(sys.argv[2].split(","))
seen = set()
text = open(path, encoding="utf-8", errors="replace").read()
for line in text.splitlines():
    try:
        m = json.loads(line)
    except ValueError:
        continue
    if m.get("reason") != "compiler-message" or not m["message"].get("code"):
        continue
    code = m["message"]["code"]["code"]
    span = next((s for s in m["message"]["spans"] if s["is_primary"]), None)
    if code in lints and span:
        seen.add(f'{span["file_name"]}:{span["line_start"]}: {code}: {m["message"]["message"]}')
# Human output (cargo ndk): "warning: msg" then " --> file:line:col"
lines = text.splitlines()
for i, l in enumerate(lines):
    if l.startswith("warning: ") and any(k in "\n".join(lines[i:i + 12]) for k in lints):
        loc = next((x.split("--> ")[1] for x in lines[i + 1:i + 4] if "--> " in x), None)
        if loc:
            f, ln = loc.split(":")[0], loc.split(":")[1]
            lint = next((k for k in lints if k in "\n".join(lines[i:i + 12])), "?")
            seen.add(f"{f}:{ln}: {lint}: {l[9:]}")
for s in sorted(seen, key=lambda s: (s.split(":")[0], int(s.split(":")[1]))):
    print(s)
print(f"TOTAL {len(seen)}")
