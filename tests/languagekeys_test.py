#!/usr/bin/env python3
"""Text by key (Language.t("mail.card.title") in QML, tr("mail.card.title") in Python): a pill uses only its
own keys and the bar's ("bar."), the framework only the bar's; and both engines (elements/Language.qml byKey,
elements/scripts/language.py by_key) find a text the same way: the language's file, then the pill's
en.json, else the key; {name} filled in, plurals by "count", the decimal mark as the language writes it.

    python3 tests/languagekeys_test.py      (exit 1 on a failure; needs node for the QML side)
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail and not ok else ""))
    bad += not ok


# ── whose keys: a pill's code asks only for its own and the bar's; the framework only the bar's ──
CALL = re.compile(r"""\b(?:Language\.t|tr|self\.t|pill\.t|t)\(\s*["'`]([a-z][A-Za-z0-9]*)\.[A-Za-z0-9_.]*["'`$]""")
ENGINES = {"elements/Language.qml", "elements/scripts/language.py"}
wrong = []
for path in sorted(list(HERE.glob("**/*.qml")) + list(HERE.glob("**/*.py"))):
    rel = path.relative_to(HERE).as_posix()
    if rel in ENGINES or rel.startswith((".claude/", "tests/", "devtools/", "demo/")) or "/." in "/" + rel:
        continue
    parts = rel.split("/")
    mine = parts[1] if parts[0] == "pills" and len(parts) > 2 else None
    for ns in CALL.findall(path.read_text(encoding="utf-8", errors="replace")):
        if ns != "bar" and ns != mine:
            wrong.append(f"{rel}: {ns}.…")
check("a pill asks only for its own keys and the bar's", not wrong, ", ".join(sorted(set(wrong))[:8]))

# ── the two engines, on the same files ──
EN = {"card.title": "Mail", "reply": "Reply to {name}…", "count": {"one": "{count} mail", "other": "{count} mails"},
      "only_en": "Only English", "size": "{size} MB"}
SV = {"card.title": "E-post", "reply": "Svara {name}…", "count": {"one": "{count} brev", "other": "{count} brev"},
      "only_en": "", "size": "{size} MB"}
PL = {"count": {"one": "{count} list", "few": "{count} listy", "many": "{count} listów"}}
CASES = [  # (language, key, values, expected)
    ("sv", "mail.card.title", None, "E-post"),
    ("sv", "mail.reply", {"name": "Ann"}, "Svara Ann…"),
    ("sv", "mail.count", {"count": 1}, "1 brev"),
    ("sv", "mail.only_en", None, "Only English"),             # "" in sv: en.json's
    ("sv", "mail.size", {"size": 2.5}, "2,5 MB"),
    ("de", "mail.card.title", None, "Mail"),                    # no de.json: en.json's
    ("pl", "mail.count", {"count": 3}, "3 listy"),
    ("pl", "mail.count", {"count": 5}, "5 listów"),
    ("pl", "mail.reply", {"name": "Ann"}, "Reply to Ann…"),    # not in pl: en.json's, English rules
    ("en", "mail.count", {"count": 1}, "1 mail"),
    ("fr", "mail.count", {"count": 0}, "0 mails"),             # no fr.json: en.json's forms by English rules (fr: 0 is "one")
    ("sv", "mail.nothing.here", None, "mail.nothing.here"),    # in no file: the key
    ("sv", "mail.reply", {}, "Svara {name}…"),                  # a value not given: left as it is
    ("sv", "bar.cancel", None, "Avbryt"),
]
DEC = {"sv": ",", "pl": ",", "de": ",", "fr": ",", "en": "."}

# Python: a bar folder of its own (language.py finds files from where it is)
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    shutil.copytree(HERE / "elements/scripts", root / "elements/scripts")
    (root / "pills/mail/languages").mkdir(parents=True)
    (root / "pills/mail/scripts").mkdir()
    (root / "pills/mail/languages/en.json").write_text(json.dumps({"text": EN}))
    (root / "pills/mail/languages/sv.json").write_text("// Swedish\n" + json.dumps({"text": SV}))
    (root / "pills/mail/languages/pl.json").write_text(json.dumps({"text": PL}))
    (root / "languages").mkdir()
    for code in ("en", "sv", "pl", "de", "fr"):
        (root / "languages" / f"{code}.json").write_text(json.dumps(
            {"decimal": DEC[code], "text": {"cancel": {"en": "Cancel", "sv": "Avbryt"}.get(code, "")}}))
    (root / "languages/en.json").write_text(json.dumps({"decimal": ".", "text": {"cancel": "Cancel"}}))
    script = root / "pills/mail/scripts/probe.py"
    script.write_text(
        "import json, sys\n"
        f"sys.path.insert(0, {str(root / 'elements/scripts')!r})\n"
        "import language\n"
        "out = []\n"
        "for code, key, values in json.load(sys.stdin):\n"
        "    language.use(code); out.append(language.tr(key, **(values or {})))\n"
        "print(json.dumps(out))\n")
    r = subprocess.run(["python3", "-I", str(script)], input=json.dumps([c[:3] for c in CASES]), capture_output=True,
                       text=True, env={"HOME": tmp, "PATH": "/usr/bin:/bin"})
    got = json.loads(r.stdout) if r.stdout else []
    for (code, key, values, want), g in zip(CASES, got or [None] * len(CASES)):
        check(f"Python {code} {key} {values or ''}", g == want, f"{g!r}, not {want!r}" + (r.stderr[-200:] if not got else ""))
    check("Python: one warning for a key in no file", r.stderr.count("mail.nothing.here") == 1, r.stderr[-300:])

# QML: byKey, fill and pluralOf out of Language.qml as they are, with the same files
src = (HERE / "elements/Language.qml").read_text()


def fn(name):
    start = src.index(f"    function {name}(")
    return src[start:src.index("\n    }\n", start) + 6]


if shutil.which("node"):
    shape = re.search(r"readonly property var keyShape: (/.*/)\n", src).group(1)
    js = f"""
const pills = {{ mail: {{ en: {json.dumps(EN)}, sv: {json.dumps(SV)}, pl: {json.dumps(PL)} }} }};
const bar = {{ en: {{ cancel: "Cancel" }}, sv: {{ cancel: "Avbryt" }} }};
const DEC = {json.dumps(DEC)};
const warnings = [];
const console = {{ warn: s => warnings.push(s) }};
const root = {{ lang: "en", locale: {{ toString: (v, f, n) => v.toFixed(n).replace(".", DEC[root.lang]) }} }};
let pack, enPack, pillText, warned = {{}}, barRead = true;     // (the files are given: no reading)
const keyShape = {shape};
{fn("pluralOf")}
{fn("fill")}
{fn("byKey")}
const out = [];
for (const [code, key, values] of {json.dumps([c[:3] for c in CASES])}) {{
    root.lang = code;
    pack = {{ text: bar[code] }}; enPack = {{ text: bar.en }};
    pillText = {{ mail: {{ here: code === "en" ? undefined : pills.mail[code], en: pills.mail.en }} }};
    out.push(byKey(key, values));
}}
console.log = undefined;
process.stdout.write(JSON.stringify({{ out, warnings }}));
"""
    r = subprocess.run(["node", "-e", js], capture_output=True, text=True)
    res = json.loads(r.stdout) if r.stdout else {"out": [], "warnings": []}
    for (code, key, values, want), g in zip(CASES, res["out"] or [None] * len(CASES)):
        check(f"QML {code} {key} {values or ''}", g == want, f"{g!r}, not {want!r}" + (r.stderr[-300:] if not res["out"] else ""))
    check("QML: one warning for a key in no file", sum("mail.nothing.here" in w for w in res["warnings"]) == 1, res["warnings"])
else:
    print("(no node: the QML side not checked)")

print(f"\n{'all passed' if not bad else f'{bad} failed'}")
sys.exit(1 if bad else 0)
