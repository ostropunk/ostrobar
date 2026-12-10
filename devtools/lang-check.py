#!/usr/bin/env python3
"""Check the translations in languages/ against the code.

    devtools/lang-check.py [code …]      every language file, or only these (e.g. sv)

For each language it lists:
  missing   text the code shows (L.t(text) in QML, self.t(text) in the Python scripts, tr(text) in the
            install helper and the setups, T text in install.sh) that the file
            doesn't translate yet: copy the printed lines into its "strings"
  empty     entries that are there but still "" (shown in English)
  unused    entries whose English isn't in the code any more: the text changed or went away

Text that reaches L.t through a variable (weather descriptions, power labels …) can't be seen
as a call, so an entry counts as used when its English appears anywhere in the code as a string;
the missing list therefore also takes such entries from the other languages' files.
Exit status 1 when anything is missing (for a check before a commit).
"""
import json
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "elements", "scripts"))
import needs  # noqa: E402  (the bar's JSON reader: needs.loads)

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LANG_DIR = os.path.join(ROOT, "languages")
STRING = r'"((?:[^"\\\n]|\\.)*)"'
CALLS = [re.compile(r"\bL\.t\(\s*" + STRING),                          # QML
         re.compile(r"\b(?:self|mail|pill)\.t\(\s*" + STRING),          # Python (pill.t: a Python pill), double quotes
         re.compile(r"\b(?:self|mail|pill)\.t\(\s*'((?:[^'\\\n]|\\.)*)'"),  # Python, single quotes
         re.compile(r"\btr\(\s*" + STRING),                            # the install helper, the setups (elements/scripts/lang.py)
         re.compile(r"\btr\(\s*'((?:[^'\\\n]|\\.)*)'"),
         re.compile(r"(?:^|[\s(])T\s+" + STRING, re.M),                # install.sh's T function
         re.compile(r"\bL\.n\(\s*\{[^}]*?\bother\s*:\s*" + STRING)]     # QML plurals: L.n with its forms' other text
# the plural forms each language's rule uses (elements/L.qml pluralOf); a plural entry needs all of them
FORMS = {"ja": {"other"}, "pl": {"one", "few", "many"}, "ro": {"one", "few", "other"}}


def unescape(s):
    try:
        return json.loads('"' + s + '"')
    except ValueError:
        return s

def code_files():
    for d, dirs, files in os.walk(ROOT):
        dirs[:] = [x for x in dirs if x not in (".git", "languages", "__pycache__", "tests", "demo")]
        for f in files:
            if f in ("ostrobar.py", "lang-convert.py", "lang-keys.py"):      # their t(…) are examples, not text
                continue
            if f.endswith(".qml") or f == "pill.py" or (f.endswith(".py") and (os.sep + "scripts" in d or d.endswith((os.sep + "commands", os.sep + "devtools", os.sep + "theming")))) \
                    or (f.endswith(".sh") and (d == ROOT or os.sep + "pills" + os.sep in d + os.sep)):
                yield os.path.join(d, f)


def main():
    called, literals = set(), set()
    for path in code_files():
        src = open(path, encoding="utf-8").read()
        for rx in CALLS:
            called.update(unescape(m) for m in rx.findall(src))
        literals.update(unescape(m) for m in re.findall(STRING, src))
        literals.update(unescape(m) for m in re.findall(r"'((?:[^'\\\n]|\\.)*)'", src))

    literals |= called                  # a call is a use (install.sh's quotes inside $(T …) pair up oddly for the scan above)
    # a key ("mail.card.title", or the start of one put together) is no English text: check_keys has those
    called = {c for c in called if not re.fullmatch(r"[a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*", c)}

    langs = {}
    for f in sorted(os.listdir(LANG_DIR)):
        if f.endswith(".json"):
            try:
                langs[f[:-5]] = needs.loads(open(os.path.join(LANG_DIR, f), encoding="utf-8").read())
            except ValueError as e:
                print(f"languages/{f}: not valid JSON: {e}")
    wanted = set(called)
    for spec in langs.values():
        wanted |= {k for k in spec.get("strings", {}) if k in literals}

    only = [a for a in sys.argv[1:] if not a.startswith("--")]
    missing_any = False
    for code, spec in langs.items():
        if only and code not in only:
            continue
        # a Python pill's own languages/<code>.json (pill.t looks there first) counts too
        own = {}
        for f in sorted(Path(ROOT, "pills").glob(f"*/languages/{code}.json")):
            try:
                own.update(needs.loads(f.read_text(encoding="utf-8")).get("strings", {}))
            except ValueError as e:
                print(f"{f.relative_to(ROOT)}: not valid JSON: {e}")
        strings = {**own, **spec.get("strings", {})}
        mine = spec.get("strings", {})
        if code == "en" and not mine:
            print(f"en ({spec.get('name', '')}): the code's own language, nothing to translate\n")
            continue
        missing = sorted(wanted - set(strings))
        empty = sorted(k for k, v in mine.items() if v == "")
        # a plural entry (an object of forms) with a form its language needs left out
        need = FORMS.get(code.split("_")[0], {"one", "other"})
        forms = sorted(f"{k}: {', '.join(sorted(need - set(v)))}" for k, v in mine.items() if isinstance(v, dict) and need - set(v))
        if forms:
            print(f"  {code}: plural forms missing: " + "; ".join(forms))
            missing_any = True
        unused = sorted(k for k in mine if k not in literals)
        missing_any |= bool(missing)
        print(f"{code} ({spec.get('name', '?')}): {len(mine)} entries (+{len(own)} in pills' own files), "
              f"{len(missing)} missing, {len(empty)} empty, {len(unused)} unused")
        if missing:
            print("  missing (add to \"strings\", then translate):")
            for k in missing:
                print(f"        {json.dumps(k, ensure_ascii=False)}: \"\",")
        if empty:
            print("  empty: " + ", ".join(json.dumps(k, ensure_ascii=False) for k in empty))
        if unused:
            print("  unused: " + ", ".join(json.dumps(k, ensure_ascii=False) for k in unused))
        print()
    missing_any |= check_keys(only, "--confirm" in sys.argv)
    sys.exit(1 if missing_any else 0)


# ── text by key: pills/<name>/languages/<code>.json "text" (the bar's: languages/<code>.json "text") ──
KEY = r"([a-z][A-Za-z0-9]*\.[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)"
KEY_CALLS = [re.compile(r"\bL\.t\(\s*[\"']" + KEY + r"[\"']"),                     # QML
             re.compile(r"\b(?:tr|self\.t|pill\.t|t)\(\s*[\"']" + KEY + r"[\"']")]    # Python
# a key put together in the code (L.t("weather.condition." + code), L.t(`weather.condition.${code}`)):
# every key with that start counts as used
KEY_STARTS = [re.compile(r"\b(?:L\.t|tr|self\.t|pill\.t)\(\s*[\"']([a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*\.)[\"']\s*\+"),
              re.compile(r"\b(?:L\.t|tr|self\.t|pill\.t)\(\s*`([a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*\.)\$\{"),
              re.compile(r"\"([a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*\.)\$")]        # a shell script's "lockKey.install.$1"
KEY_STARTS.append(re.compile(r"""["']([a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*\.)["']\s*\+"""))     # held: "bar.kind." + want
KEY_NAMED = re.compile(r"""["']([a-z][A-Za-z0-9]*\.[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)["']""")      # a key held, asked for later


def source_hash(value):
    """which English a translation was made from: a short hash of en.json's entry"""
    import hashlib
    return hashlib.sha1(json.dumps(value, ensure_ascii=False, sort_keys=True).encode()).hexdigest()[:8]


def write_from(path, sources):
    """put "from": { key: hash } into a language file, leaving the rest of its text (comments) as it is"""
    src = path.read_text(encoding="utf-8")
    block = '"from": {' + ",".join(f'\n        {json.dumps(k)}: "{v}"' for k, v in sorted(sources.items())) + "\n    }"
    m = re.search(r'"from"\s*:\s*\{[^{}]*\}', src)
    if m:
        src = src[:m.start()] + block + src[m.end():]
    else:
        end = src.rstrip().rfind("}")
        body = src[:end].rstrip()
        src = body + (",\n    " if not body.endswith("{") else "\n    ") + block + "\n}\n"
    path.write_text(src, encoding="utf-8")


def key_uses():
    """every key the code asks for, the starts of the keys it puts together, and the keys it only
    names (a quoted "pill.key" held for later: a ternary, a property, a table), by pill ("bar" too)"""
    used, starts, named = {}, {}, {}
    engines = {os.path.join(ROOT, p) for p in ("elements/L.qml", "elements/scripts/lang.py", "devtools/lang-check.py")}
    for path in code_files():
        if path in engines:                 # (their L.t(…) / tr(…) are examples)
            continue
        src = open(path, encoding="utf-8").read()
        for rx in KEY_CALLS:
            for k in rx.findall(src):
                ns, key = k.split(".", 1)
                used.setdefault(ns, set()).add(key)
        for rx in KEY_STARTS:
            for k in rx.findall(src):
                ns, key = k.split(".", 1)
                if rx is KEY_STARTS[-1] and ns != "bar" and not os.path.isdir(os.path.join(ROOT, "pills", ns)):
                    continue                # (held, not asked: "org.freedesktop." + … isn't text)
                starts.setdefault(ns, set()).add(key)
        for k in KEY_NAMED.findall(src):
            ns, key = k.split(".", 1)
            named.setdefault(ns, set()).add(key)
    return used, starts, named


def config_texts(pill):
    """a pill's words in its <Name>Config.json, as config.* keys: "about" (its comment's first sentence,
    the installer's line), "gives" (its service), "extra.<name>" (its extras). L.pillConfig reads them."""
    sys.path.insert(0, os.path.join(ROOT, "commands"))
    import install
    out = {}
    if pill not in install.pill_names():         # (the examples: the installer doesn't offer them)
        return out
    about = install.describe(pill, translate=False)
    if about:
        out["config.about"] = about
    conf = needs.pill_config(pill)
    if (conf.get("service") or {}).get("gives"):
        out["config.gives"] = conf["service"]["gives"]
    for x, said in (conf.get("extras") or {}).items():
        out["config.extra." + x] = said
    return out


def check_keys(only, confirm):
    """The keyed text of each pill and the bar: what the code asks for is in en.json, what en.json
    has is asked for, every language has it all, and was translated from the English there now
    ("from": the hashes; --confirm writes them for what's translated, after a look). True: a fault."""
    used, starts, named = key_uses()
    folders = {"bar": Path(LANG_DIR)} | {p.parent.parent.name: p.parent for p in sorted(Path(ROOT, "pills").glob("*/languages/en.json"))}
    fault = False
    for ns in sorted(set(used) | set(starts)):
        if ns not in folders and ns != "bar":
            print(f"{ns}: keys asked for ({', '.join(sorted(used.get(ns, []))[:3])} …) but no pills/{ns}/languages/en.json")
            fault = True
    for ns, folder in folders.items():
        try:
            en = needs.loads((folder / "en.json").read_text(encoding="utf-8")).get("text") or {}
        except (OSError, ValueError) as e:
            print(f"{folder.relative_to(ROOT)}/en.json: {e}")
            fault = True
            continue
        if not en and ns == "bar" and not used.get("bar"):
            continue
        where = folder.relative_to(ROOT)
        asked = used.get(ns, set())
        put_together = starts.get(ns, set())
        lacking = sorted(asked - set(en))
        config = config_texts(ns) if ns != "bar" else {}
        unused = sorted(k for k in en if k not in asked and k not in named.get(ns, set()) and k not in config
                        and not any(k.startswith(s) for s in put_together))
        for k, english in config.items():       # the <Name>Config.json words: en.json says them as they are
            if en.get(k) != english:
                print(f"{where}/en.json: {k} isn't as in its Config.json: {json.dumps(english, ensure_ascii=False)[:90]}")
                fault = True
        if lacking:
            print(f"{where}/en.json lacks what the code asks for: " + ", ".join(f"{ns}.{k}" for k in lacking))
            fault = True
        if unused:
            print(f"{where}/en.json: unused " + ", ".join(unused))
        for f in sorted(folder.glob("*.json")):
            code = f.stem
            if code == "en" or (only and code not in only):
                continue
            try:
                spec = needs.loads(f.read_text(encoding="utf-8"))
            except ValueError as e:
                print(f"{f.relative_to(ROOT)}: not valid JSON: {e}")
                fault = True
                continue
            mine, made_from = spec.get("text") or {}, spec.get("from") or {}
            if not mine and not made_from:
                continue                    # (no keyed text yet in this file)
            missing = sorted(k for k in en if mine.get(k) in (None, "", {}))
            need = FORMS.get(code.split("_")[0], {"one", "other"})
            forms = sorted(k for k, v in mine.items() if isinstance(v, dict) and need - set(v))
            stale = sorted(k for k in en if k in mine and k not in missing and made_from.get(k) != source_hash(en[k]))
            extra = sorted(k for k in mine if k not in en)
            if confirm and stale:
                write_from(f, {k: source_hash(en[k]) for k in en if k in mine and k not in missing})
                print(f"{f.relative_to(ROOT)}: confirmed {len(stale)}")
                stale = []
            for what, keys in (("missing", missing), ("plural forms missing", forms),
                               ("needs a look (its English changed; then --confirm)", stale), ("not in en.json", extra)):
                if keys:
                    print(f"{f.relative_to(ROOT)}: {what}: " + ", ".join(keys))
                    fault = True
    return fault


if __name__ == "__main__":
    main()
