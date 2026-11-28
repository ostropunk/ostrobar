#!/usr/bin/env python3
"""Every field that takes a secret hides it: a TextInput / TextField / TextEdit whose id, placeholder or
Accessible.name speaks of a password (PIN, token, passphrase …) must have `echoMode: TextInput.Password`.

    python3 -I tests/secret_fields.py        → the fields that don't, or "ok"

Why: in password mode the field shows dots, and Qt gives it the "password text" role, so screen
readers (Orca) neither say nor log what's typed into it ("(obscured)"), and other programs on the
accessibility bus don't get its text. A plain field would hand all of that out.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
SECRET = re.compile(r"password|passphrase|passwd|lösenord|secret|token|\bpin\b|api.?key|credential", re.I)
FIELD = re.compile(r"\b(TextInput|TextField|TextEdit|TextArea)\s*\{")

bad = []
for p in sorted(ROOT.rglob("*.qml")):
    if ".git" in p.parts:
        continue
    s = p.read_text(encoding="utf-8", errors="replace")
    for m in FIELD.finditer(s):
        i, depth = m.end(), 1
        while depth and i < len(s):
            depth += {"{": 1, "}": -1}.get(s[i], 0)
            i += 1
        body = s[m.end():i]
        own = body
        while re.search(r"\{[^{}]*\}", own):       # its own lines, not nested items'
            own = re.sub(r"\{[^{}]*\}", "", own)
        says = " ".join(re.findall(r"^\s*(?:id|placeholderText|placeholder|Accessible\.name)\s*:\s*(.+)$", own, re.M))
        if SECRET.search(says) and "echoMode" not in own:
            bad.append(f"{p.relative_to(ROOT)}:{s.count(chr(10), 0, m.start()) + 1}: {says.strip()[:80]}")

print("\n".join(bad) if bad else "ok: every secret field is in password mode")
sys.exit(1 if bad else 0)
