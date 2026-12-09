#!/usr/bin/env python3
"""The plural rules are written twice: the bar's (elements/L.qml pluralOf, JavaScript) and the Python
scripts' (elements/scripts/lang.py plural_of). This runs both for every language file and the
numbers 0 to 200, and checks they agree; and that pill.n gives the forms and decimal mark asked for.

    python3 tests/plural_test.py      (exit 1 on a failure; needs node for the bar's side)
"""
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE / "elements/scripts"))
import lang as langpy  # noqa: E402
import ostrobar  # noqa: E402

langs = sorted(p.stem for p in (HERE / "languages").glob("*.json"))
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


# the bar's pluralOf, out of L.qml as it is, with root.lang as an argument
src = (HERE / "elements/L.qml").read_text()
start = src.index("    function pluralOf(count) {")
end = src.index("\n    }", start) + 6
fn = src[start:end].replace("function pluralOf(count)", "function pluralOf(count, lang0)").replace("root.lang", "lang0")
if shutil.which("node"):
    js = fn + f"\nconst langs = {json.dumps(langs)}; const out = {{}};\n" \
         "for (const l of langs) out[l] = Array.from({length: 201}, (_, n) => pluralOf(n, l));\n" \
         "console.log(JSON.stringify(out));"
    bar = json.loads(subprocess.run(["node", "-e", js], capture_output=True, text=True, check=True).stdout)
    for lang in langs:
        py = [langpy.plural_of(lang, n) for n in range(201)]
        diff = [n for n in range(201) if py[n] != bar[lang][n]]
        check(f"the same rule in the bar and in Python: {lang}", not diff, f"differ at {diff[:5]}")
else:
    print("(no node: the bar's side not checked)")

# pill.n: the language's forms and decimal mark
for lang, count, want in [("sv", 1, "om 1 minut"), ("sv", 5, "om 5 minuter"), ("pl", 3, "za 3 minuty"),
                          ("pl", 5, "za 5 minut"), ("ja", 5, "5分後"), ("en", 1, "in 1 minute")]:
    os.environ["OSTROBAR_LANG"] = lang
    pill = ostrobar.Pill()
    got = pill.n({"one": "in %1 minute", "other": "in %1 minutes"}, count)
    check(f"pill.n {lang} {count}", got == want, f"{got!r}, not {want!r}")
os.environ["OSTROBAR_LANG"] = "sv"
got = ostrobar.Pill().n({"one": "%1 millimetre", "other": "%1 millimetres"}, 2.4)
check("pill.n sv 2.4: decimal comma", got == "2,4 millimeter", repr(got))

print(f"\n{'all passed' if not bad else f'{bad} failed'}")
sys.exit(1 if bad else 0)
