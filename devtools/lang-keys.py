#!/usr/bin/env python3
"""Move a pill's text to keys: its translations out of the bar's languages/<code>.json "strings" into
the pill's own pills/<name>/languages/<code>.json "text", under the keys a map names.

    devtools/lang-keys.py <pill> <map.json>          write the pill's language files
    devtools/lang-keys.py --prune <map.json>         then (the code changed to keys): take the map's
                                                     English out of languages/*.json, where no code
                                                     says it any more

The map: each key (without the pill's name) and the English it was, as the code had it:

    {
      "card.title": "Updates",
      "card.package_spoken": { "en": "%1, from %2 to %3", "values": ["name", "from", "to"] },
      "card.repositories": { "en": "Repositories", "as": "{text} · {count}" },
      "notification.count": { "one": "1 update", "other": "%1 updates", "values": ["count"] }
    }

"values": what %1, %2 … are called now ({name} …). "as": the new text around the old one ({text}),
for a sentence that the code used to piece together. "one"/"other": a text with a number that was
two entries; each language gets the forms its rule uses (the "other" text for "few" and "many"),
the number as {count}. A translation that isn't there stays "" (lang-check lists it). Each written
translation is marked as made from its English ("from"), as lang-check --confirm does.
"""
import hashlib
import json
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
import needs  # noqa: E402  (the bar's JSON: needs.loads)

FORMS = {"ja": ["other"], "pl": ["one", "few", "many"], "ro": ["one", "few", "other"]}


def source_hash(value):
    """as devtools/lang-check.py's: a short hash of en.json's entry"""
    return hashlib.sha1(json.dumps(value, ensure_ascii=False, sort_keys=True).encode()).hexdigest()[:8]


def renamed(text, values):
    """%1, %2 … → {name}, {from} …"""
    for i, name in enumerate(values or [], 1):
        text = text.replace(f"%{i}", "{" + name + "}")
    return text


def entry(spec, strings, code):
    """a key's text in one language ("" when that language has no translation)"""
    if isinstance(spec, str):
        spec = {"en": spec}
    values = spec.get("values")
    if "one" in spec:
        def form(english, number_first):
            t = english if code == "en" else strings.get(english, "")
            t = t.get("other", "") if isinstance(t, dict) else t
            if not t:
                return ""
            # the "one" text had the number written out: 1 → {count}
            return re.sub(r"(?<!\d)1(?!\d)", "{count}", t, count=1) if number_first else renamed(t, values)
        one, other = form(spec["one"], True), form(spec["other"], False)
        if not one and not other:
            return ""
        forms = ["one", "other"] if code == "en" else FORMS.get(code.split("_")[0], ["one", "other"])
        return {f: (one if f == "one" else other) or other or one for f in forms}
    t = spec["en"] if code == "en" else strings.get(spec["en"], "")
    if isinstance(t, dict):                 # (an old plural entry: its forms, %1 → {count})
        return {f: renamed(v, values or ["count"]) for f, v in t.items()}
    t = renamed(t, values) if t else ""
    if t and spec.get("as"):
        t = spec["as"].replace("{text}", t)
    return t


def write(pill, mapping):
    folder = ROOT / "pills" / pill / "languages"
    folder.mkdir(exist_ok=True)
    en = {k: entry(v, {}, "en") for k, v in mapping.items()}
    for f in sorted((ROOT / "languages").glob("*.json")):
        code = f.stem
        spec = needs.loads(f.read_text(encoding="utf-8"))
        name = spec.get("name", code)
        if code == "en":
            text, made_from = en, None
        else:
            strings = spec.get("strings", {})
            text = {k: entry(v, strings, code) for k, v in mapping.items()}
            made_from = {k: source_hash(en[k]) for k, v in text.items() if v}
        out = {"text": text}
        if made_from is not None:
            out["from"] = made_from
        head = (f"// The {pill} pill's text in {name}: the English, where every text starts (keys: languages/README.md).\n"
                if code == "en" else
                f"// The {pill} pill's text in {name}. Missing or \"\": the English (en.json). \"from\": devtools/lang-check.py.\n")
        (folder / f"{code}.json").write_text(head + json.dumps(out, ensure_ascii=False, indent=4) + "\n", encoding="utf-8")
        print(f"{folder.relative_to(ROOT)}/{code}.json: {sum(1 for v in text.values() if v)} of {len(text)}")


def unescape(s):
    try:
        return json.loads('"' + s + '"')
    except ValueError:
        return s


def code_text():
    """every quoted string in the code (as lang-check reads it): what still says the English"""
    found = set()
    for d, dirs, files in os.walk(ROOT):
        dirs[:] = [x for x in dirs if x not in (".git", "languages", "__pycache__", "tests", "demo", ".claude")]
        for f in files:
            if f.endswith((".qml", ".py", ".sh", ".js")) or f.endswith("Config.json"):
                src = open(os.path.join(d, f), encoding="utf-8", errors="replace").read()
                found.update(unescape(m) for m in re.findall(r'"((?:[^"\\\n]|\\.)*)"', src))
                found.update(re.findall(r"'((?:[^'\\\n]|\\.)*)'", src))
    return found


def prune(mapping):
    """the map's English out of the bar's "strings", where no code says it any more (moved to keys).
    One entry is one line in these files; the line goes, the rest of the file stays as it is."""
    used = code_text()
    moved = set()
    for spec in mapping.values():
        spec = {"en": spec} if isinstance(spec, str) else spec
        moved |= {spec[k] for k in ("en", "one", "other") if k in spec}
    for f in sorted((ROOT / "languages").glob("*.json")):
        strings = needs.loads(f.read_text(encoding="utf-8")).get("strings", {})
        gone = {k for k in strings if k in moved and k not in used}     # (as lang-check: a string in the code is a use)
        if not gone:
            continue
        lines, kept = f.read_text(encoding="utf-8").split("\n"), []
        for line in lines:
            m = re.match(r'\s*("(?:[^"\\]|\\.)*")\s*:', line)
            if m and json.loads(m.group(1)) in gone:
                if not line.rstrip().endswith((",", "}")) and line.count("{") != line.count("}"):
                    sys.exit(f"languages/{f.name}: {m.group(1)} spans lines; take it out by hand")
                continue
            kept.append(line)
        f.write_text("\n".join(kept), encoding="utf-8")
        needs.loads(f.read_text(encoding="utf-8"))          # (still reads)
        print(f"languages/{f.name}: {len(gone)} gone")


if __name__ == "__main__":
    if sys.argv[1:2] == ["--prune"] and len(sys.argv) == 3:
        prune(needs.loads(Path(sys.argv[2]).read_text(encoding="utf-8")))
    elif len(sys.argv) == 3:
        write(sys.argv[1], needs.loads(Path(sys.argv[2]).read_text(encoding="utf-8")))
    else:
        print(__doc__)
        sys.exit(2)
