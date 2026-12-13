#!/usr/bin/env python3
"""Check the translations against the code: the bar's (languages/<code>.json "text", keys bar.*)
and each pill's (pills/<name>/languages/<code>.json "text", keys <name>.*).

    devtools/language-check.py [code …] [--confirm]     every language, or only these (e.g. sv)

It reports, as faults:
  a call with no key   Language.t / tr / self.t / pill.t / T given a text of its own: it would stay English
  lacks                a key the code asks for that en.json (the source) doesn't have
  missing              a key a language doesn't translate yet (or "": shown in English)
  needs a look         a translation made from an English that has changed since ("from": its hash);
                       after a look, --confirm writes the new hashes
  not in en.json       a translation of a key that's gone
and, not as a fault, what en.json has that no code asks for (unused).
A key put together in the code (Language.t("weather.symbol." + n)) counts every key with that start.
Exit status 1 on a fault (for a check before a commit).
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
         re.compile(r"\btr\(\s*" + STRING),                            # the install helper, the setups (elements/scripts/language.py)
         re.compile(r"\btr\(\s*'((?:[^'\\\n]|\\.)*)'"),
         re.compile(r"(?:^|[\s(])T\s+" + STRING, re.M)]                # install.sh's T function
# the plural forms each language's rule uses (elements/Language.qml pluralOf); a plural entry needs all of them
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
            if f == "ostrobar.py":      # its t(…) are examples, not text
                continue
            if f.endswith(".qml") or f == "pill.py" or (f.endswith(".py") and (os.sep + "scripts" in d or d.endswith((os.sep + "commands", os.sep + "devtools", os.sep + "theming")))) \
                    or (f.endswith(".sh") and (d == ROOT or os.sep + "pills" + os.sep in d + os.sep)):
                yield os.path.join(d, f)


def main():
    # every call's text is a key: anything else would stay English (the "strings" of old are gone)
    fault = False
    for path in code_files():
        src = open(path, encoding="utf-8").read()
        for rx in CALLS:
            for m in rx.findall(src):
                if not re.fullmatch(r"[a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*", unescape(m)):
                    print(f"{os.path.relpath(path, ROOT)}: a call with no key: {json.dumps(unescape(m), ensure_ascii=False)[:90]}")
                    fault = True
    only = [a for a in sys.argv[1:] if not a.startswith("--")]
    fault |= check_keys(only, "--confirm" in sys.argv)
    sys.exit(1 if fault else 0)


# ── text by key: pills/<name>/languages/<code>.json "text" (the bar's: languages/<code>.json "text") ──
KEY = r"([a-z][A-Za-z0-9]*\.[A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)"
KEY_CALLS = [re.compile(r"\bL\.t\(\s*[\"']" + KEY + r"[\"']"),                     # QML
             re.compile(r"\b(?:tr|self\.t|pill\.t|t)\(\s*[\"']" + KEY + r"[\"']")]    # Python
# a key put together in the code (Language.t("weather.condition." + code), Language.t(`weather.condition.${code}`)):
# every key with that start counts as used
KEY_STARTS = [re.compile(r"\b(?:Language\.t|tr|self\.t|pill\.t)\(\s*[\"']([a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*\.)[\"']\s*\+"),
              re.compile(r"\b(?:Language\.t|tr|self\.t|pill\.t)\(\s*`([a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]*\.)\$\{"),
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
    engines = {os.path.join(ROOT, p) for p in ("elements/Language.qml", "elements/scripts/language.py", "devtools/language-check.py")}
    for path in code_files():
        if path in engines:                 # (their Language.t(…) / tr(…) are examples)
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
    the installer's line), "gives" (its service), "extra.<name>" (its extras). Language.pillConfig reads them."""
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


def key_texts(ns):
    """the words ⚙ → Keyboard shortcuts calls each action by (KeyMap.label: <owner>.key_<what>): the bar's
    (keys/arrows.json's and keys/hyprland.json's actions named bar.…, and key_mode), a pill's (its
    Config.json "keys" and "hyprland" actions named <pill>.…)."""
    import keys     # (elements/scripts/keys.py: label_key, the one spelling)
    if ns == "bar":
        actions = list(needs.loads(Path(ROOT, "keys", "arrows.json").read_text())["bar"])
        actions += list(needs.loads(Path(ROOT, "keys", "hyprland.json").read_text()))
        return {"key_mode"} | {keys.label_key(a).split(".", 1)[1] for a in actions if a.startswith("bar.")}
    found = sorted(Path(ROOT, "pills", ns).glob("*Config.json"))
    conf = needs.loads(found[0].read_text(encoding="utf-8")) if found else {}
    actions = [a for part in ("keys", "hyprland") for a in (conf.get(part) or {})]
    return {keys.label_key(a).split(".", 1)[1] for a in actions if a.startswith(ns + ".")}


def setting_texts(pill):
    """the keys a pill's settings can be worded by (Language.pillSetting): setting.<key> (its name),
    setting.<key>.note (what it does), setting.<key>.option.<value> (a value its Config.json comment
    lists, as `"value"  what it is`: two or more). {key: [the keys it needs]}"""
    found = sorted(Path(ROOT, "pills", pill).glob("*Config.json"))
    if not found:
        return {}
    path = found[0]
    text = path.read_text(encoding="utf-8")
    settings = needs.loads(text).get("settings") or {}
    out, above, depth, inside = {}, [], 0, False
    for line in text.splitlines():
        s = line.strip()
        if not inside:
            inside = bool(re.match(r'"settings"\s*:\s*\{', s))
            depth = 1 if inside else 0
            continue
        if s.startswith("//"):
            above.append(s[2:].strip())
            continue
        m = re.match(r'"([^"]+)"\s*:', s) if depth == 1 else None
        if m and m.group(1) in settings:
            tail = re.search(r'(?<!:)//(.*)$', s)
            lines = above + ([tail.group(1).strip()] if tail else [])
            opts = [x.group(1) for x in (re.match(r'^"([^"]*)"\s{2,}', l) for l in lines) if x]
            key = m.group(1)
            out[key] = [f"setting.{key}", f"setting.{key}.note"] + (
                [f"setting.{key}.option.{option_key(v)}" for v in opts] if len(opts) >= 2 else [])
        above = []
        depth += s.count("{") + s.count("[") - s.count("}") - s.count("]")
        if depth <= 0:
            break
    return out


def option_key(v):     # as Language.optionKey
    return "empty" if v == "" else re.sub(r"[^A-Za-z0-9_]", "_", v)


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
        # its settings in its own words (⚙ Pills)
        wordable = setting_texts(ns) if ns != "bar" else {}
        worded = {k for keys in wordable.values() for k in keys}
        keyed = key_texts(ns)
        short_keys = sorted(k for k in keyed if en.get(k) in (None, ""))
        if short_keys:
            print(f"{where}/en.json: ⚙ needs its words for its keys: " + ", ".join(short_keys))
            fault = True
        if ns != "bar":     # every pill: its name, description and settings in its own words
            short = sorted(k for k in worded | {"pill_name", "description"} if en.get(k) in (None, ""))
            if short:
                print(f"{where}/en.json: ⚙ needs its words for: " + ", ".join(short))
                fault = True
        unused = sorted(k for k in en if k not in asked and k not in named.get(ns, set()) and k not in config
                        and k not in worded and k not in keyed and k not in ("pill_name", "description")
                        and not re.match(r"setting\.\w+\.option\.\w+\.note$", k) and not any(k.startswith(s) for s in put_together))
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
