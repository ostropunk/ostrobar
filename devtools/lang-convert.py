#!/usr/bin/env python3
"""Move a pill's text (or the bar's own) from English-as-key to keys, code and translations together.

    devtools/lang-convert.py <pill> [--dry-run]     pills/<pill>/: its calls and languages/<code>.json
    devtools/lang-convert.py bar [--dry-run]        the bar's own (elements/, commands/, theming/, the
                                                    root's .qml and install.sh): "bar." keys, in the
                                                    "text" of languages/<code>.json

For each call with its English written out (L.t("Check for updates", a), L.n({ one: …, other: … }, n),
self.t / pill.t / tr / mail.t in Python, T "…" in install.sh) it
  - makes a key from the English (readable: "check_for_updates"; the same English, one key),
  - names the values after what the code passes in (modelData.name → {name}; a count → {count}),
  - rewrites the call: L.t("updates.check_for_updates", { name: modelData.name }),
  - writes the English to en.json and each language's translation (from the bar's "strings",
    %1 → {name}) to <code>.json, marked as made from that English ("from"),
then takes out of the bar's "strings" what no code says any more.
A call it can't move by itself (the text in a variable, %1 with no value given, a text pieced
together) is listed, to do by hand. Run devtools/lang-check.py after.
"""
import hashlib
import json
import keyword
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "elements" / "scripts"))
import needs  # noqa: E402

FORMS = {"ja": ["other"], "pl": ["one", "few", "many"], "ro": ["one", "few", "other"]}
DRY = "--dry-run" in sys.argv


def source_hash(value):
    """as devtools/lang-check.py's"""
    return hashlib.sha1(json.dumps(value, ensure_ascii=False, sort_keys=True).encode()).hexdigest()[:8]


# ── reading a call ──
def scan_args(src, i):
    """the arguments of a call whose "(" is just before i: ([raw text of each], index after ")"), or
    None. Strings (' " `, with ${…} in templates), brackets and comments are skipped over."""
    args, start, depth, n = [], i, 0, len(src)
    while i < n:
        c = src[i]
        if c in "\"'`":
            q, i = c, i + 1
            while i < n and src[i] != q:
                if src[i] == "\\":
                    i += 1
                elif q == "`" and src.startswith("${", i):
                    d, i = 1, i + 2
                    while i < n and d:
                        d += {"{": 1, "}": -1}.get(src[i], 0)
                        i += 1
                    continue
                i += 1
        elif src.startswith("//", i) and src[i - 1:i] != ":":
            i = src.find("\n", i)
            if i < 0:
                return None
            continue
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                if c != ")":
                    return None
                last = src[start:i].strip()
                if last or args:
                    args.append(last)
                return args, i + 1
            depth -= 1
        elif c == "," and depth == 0:
            args.append(src[start:i].strip())
            start = i + 1
        i += 1
    return None


def literal(arg, python):
    """the text of an argument that is one string literal, else None"""
    m = re.fullmatch(r'"((?:[^"\\\n]|\\.)*)"', arg) or re.fullmatch(r"'((?:[^'\\\n]|\\.)*)'", arg)
    if not m:
        return None
    body = m.group(1)
    if arg[0] == "'":
        body = body.replace("\\'", "'").replace('"', '\\"')
    try:
        return json.loads('"' + body + '"')
    except ValueError:
        return None


def to_literal(text):
    return json.dumps(text, ensure_ascii=False)


def plural_forms(arg):
    """{ one: "…", other: "…" } written out → {"one": …, "other": …}, else None"""
    m = re.fullmatch(r"\{(.*)\}", arg.strip(), re.S)
    if not m:
        return None
    out = {}
    for part in re.finditer(r"""(\w+)\s*:\s*("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')""", m.group(1)):
        t = literal(part.group(2), False)
        if t is None:
            return None
        out[part.group(1)] = t
    rest = re.sub(r"""(\w+)\s*:\s*("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')""", "", m.group(1)).replace(",", "").strip()
    return out if "other" in out and not rest else None


# ── names ──
def slug(english, taken):
    words = re.findall(r"[A-Za-z0-9]+", re.sub(r"%\d", " ", english).lower())
    base = "_".join(words[:6]) or "text"
    key, n = base, 2
    while key in taken and taken[key] != english:
        key, n = f"{base}_{n}", n + 1
    return key


VAGUE = {"text", "s", "self", "forms", "args", "vars", "value", "values", "i", "x", "e", "a", "b", "d", "t"}


def value_name(expr, used):
    """a readable name for a value from the code that gives it"""
    e = re.split(r"\?\?|\|\||&&|\?|\bor\b|\band\b|\bif\b", expr)[0].strip()
    e = re.sub(r"\.toFixed\(.*$|\.toString\(.*$|\.trim\(.*$|\.join\(.*$|\.toUpperCase\(.*$|\.toLowerCase\(.*$", "", e)
    # a wrapper (L.cap(x), String(x), Math.round(x), L.t("…") …): the name of what's inside
    w = re.fullmatch(r"(?:L\.cap|String|Number|Math\.round|Math\.floor|Math\.ceil|Math\.abs|str|int|round|abs|L\.pad)\((.*)\)", e, re.S)
    if w:
        return value_name(w.group(1), used)
    if re.match(r"""L\.t\(\s*["'][a-z][A-Za-z0-9]*\.([A-Za-z0-9_.]+)["']""", e):
        e = re.match(r"""L\.t\(\s*["'][a-z][A-Za-z0-9]*\.([A-Za-z0-9_.]+)["']""", e).group(1).split(".")[-1]
    m = re.search(r"([A-Za-z_]\w*)\s*\([^()]*(?:\([^()]*\)[^()]*)*\)\s*$", e)        # a call: its name
    name = m.group(1) if m else (re.findall(r"[A-Za-z_]\w*", e) or ["value"])[-1]
    if name in ("length", "size") or name.endswith("Count"):
        name = "count"
    name = re.sub(r"(?<=[a-z0-9])([A-Z])", r"_\1", name).lower()
    if name in VAGUE or keyword.iskeyword(name) or name in ("str", "int", "len", "round", "abs", "max", "min", "number"):
        name = "value"
    out, n = name, 2
    while out in used:
        out, n = f"{name}{n}", n + 1
    return out


# ── the files ──
def files_of(target):
    if target == "bar":
        fs = [p for p in ROOT.glob("*.qml")] + [p for p in (ROOT / "elements").rglob("*.qml") if p.name != "L.qml"] + list((ROOT / "elements").rglob("*.js")) \
            + [p for p in (ROOT / "elements" / "scripts").glob("*.py") if p.name not in ("lang.py", "ostrobar.py")] \
            + list((ROOT / "commands").glob("*.py")) + list((ROOT / "theming").glob("*.py")) + [ROOT / "install.sh"]
    else:
        fs = [p for p in (ROOT / "pills" / target).rglob("*") if p.suffix in (".qml", ".js", ".py", ".sh")]
    skip = {(ROOT / a.split("=", 1)[1]).resolve() for a in sys.argv if a.startswith("--except=")}
    return sorted(p for p in fs if p.is_file() and p.resolve() not in skip)       # (--except=install.sh …)


QML_CALL = re.compile(r"\bL\.([tn])\(")
PY_CALL = re.compile(r"(?<![\w.])(self\.t|pill\.t|mail\.t|self\.mail\.t|lang\.tr|tr|t)\(")
SH_CALL = re.compile(r"(?<![\w-])T \"((?:[^\"\\\n]|\\.)*)\"((?: +(?:\"(?:[^\"\\\n]|\\.)*\"|'[^'\n]*'|\$\{?\w+\}?))*)")


def main():
    target = [a for a in sys.argv[1:] if not a.startswith("--")][0]
    ns = target
    langs = {}
    for f in sorted((ROOT / "languages").glob("*.json")):
        langs[f.stem] = needs.loads(f.read_text(encoding="utf-8")).get("strings", {})
    folder = ROOT / "languages" if target == "bar" else ROOT / "pills" / target / "languages"
    existing = {}
    for code in langs:
        try:
            existing[code] = needs.loads((folder / f"{code}.json").read_text(encoding="utf-8"))
        except OSError:
            existing[code] = {}
    en_old = (existing.get("en") or {}).get("text") or {}
    taken = {k: None for k in en_old}       # key → English (None: a key there before)
    entries = {}                            # English (or plural other) → { key, names, plural }
    by_hand, changed = [], {}

    def entry_for(english, n_args, names_wanted, plural=None):
        e = entries.get(english)
        if e is None:
            key = slug(english, taken)
            taken[key] = english
            e = entries[english] = {"key": key, "names": names_wanted, "plural": plural}
        return e

    for path in files_of(target):
        src = path.read_text(encoding="utf-8")
        rel = path.relative_to(ROOT).as_posix()
        out, pos = [], 0
        python = path.suffix == ".py"
        if path.suffix == ".sh":
            # install.sh's T "text" args…: T "bar.key" args (its T reads the keys too)
            def sh_sub(m):
                english = json.loads('"' + m.group(1) + '"')
                if re.fullmatch(r"[a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]+", english):
                    return m.group(0)
                args = re.findall(r"\"(?:[^\"\\\n]|\\.)*\"|'[^'\n]*'|\$\{?\w+\}?", m.group(2) or "")
                need = max([int(x) for x in re.findall(r"%(\d)", english)] or [0])
                if need > len(args):
                    by_hand.append(f"{rel}: T \"{english}\" (%{need}, {len(args)} given)")
                    return m.group(0)
                names = []
                for a in args[:need]:
                    names.append(value_name(re.sub(r"[\"'${}]", "", a) or "value", names))
                e = entry_for(english, need, names)
                # name="…" as one word: a quoted value as it is, a bare $var put in quotes (no splitting)
                vals = [f"{nm}={a}" if a[0] in "\"'" else f'"{nm}={a}"' for nm, a in zip(e["names"], args)]
                return f'T "{ns}.{e["key"]}"' + (" " + " ".join(vals) if args else "")
            new = SH_CALL.sub(sh_sub, src)
            if new != src:
                changed[path] = new
            continue
        rx = PY_CALL if python else QML_CALL
        if python and not re.search(r"\bt = (self\.)?\w*\.?t\b|def t\(", src):
            rx = re.compile(r"(?<![\w.])(self\.t|pill\.t|mail\.t|self\.mail\.t|lang\.tr|tr)\(")

        def conv(src):
            out, pos = [], 0
            for m in rx.finditer(src):
                if m.start() < pos:
                    continue
                got = scan_args(src, m.end())
                if not got:
                    continue
                args, end = got
                call = src[m.start():end]
                fn = m.group(1)
                if not args:
                    continue
                if not python and fn == "n":
                    forms = plural_forms(args[0])
                    if not forms or len(args) < 2:
                        by_hand.append(f"{rel}: {call[:90]}")
                        continue
                    count, rest = conv(args[1]), [conv(a) for a in args[2:]]
                    names = ["count"]
                    for a in rest:
                        names.append(value_name(a, names))
                    e = entry_for(forms["other"], len(args) - 1, names, plural=forms)
                    values = ", ".join(f"{nm}: {a}" for nm, a in zip(e["names"], [count] + rest))
                    new = f'L.t("{ns}.{e["key"]}", {{ {values} }})'
                else:
                    english = literal(args[0], python)
                    if english is None:
                        if not re.fullmatch(r"""["'][a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]+["']""", args[0]):
                            by_hand.append(f"{rel}: {call[:90]}")
                        continue
                    if re.fullmatch(r"[a-z][A-Za-z0-9]*\.[A-Za-z0-9_.]+", english):
                        continue                    # (a key already)
                    rest = [conv(a) for a in args[1:]]
                    need = max([int(x) for x in re.findall(r"%(\d)", english)] or [0])
                    if need != len(rest) or any(a.startswith("*") for a in rest):
                        by_hand.append(f"{rel}: {call[:90]} (%{need}, {len(rest)} given)")
                        continue
                    names = []
                    for a in rest:
                        names.append(value_name(a, names))
                    e = entry_for(english, len(rest), names)
                    if python:
                        values = "".join(f", {nm}={a}" for nm, a in zip(e["names"], rest))
                        q = args[0][0]          # (its own quotes: inside an f-string they matter before 3.12)
                        new = f'{fn}({q}{ns}.{e["key"]}{q}{values})'
                    else:
                        values = ", ".join(f"{nm}: {a}" for nm, a in zip(e["names"], rest))
                        new = f'L.t("{ns}.{e["key"]}"' + (f", {{ {values} }})" if rest else ")")
                out.append(src[pos:m.start()])
                out.append(new)
                pos = end
            if not out:
                return src
            out.append(src[pos:])
            return "".join(out)

        new_src = conv(src)
        if new_src != src:
            changed[path] = new_src

    # ── the language files ──
    def named(text, names, count_first=False):
        for i, nm in enumerate(names, 1):
            text = text.replace(f"%{i}", "{" + nm + "}")
        return text

    def translated(e, english, strings, code):
        t = english if code == "en" else strings.get(english, "")
        if e["plural"]:
            forms = e["plural"] if code == "en" else (t if isinstance(t, dict) else ({"other": t} if t else {}))
            if not forms:
                return ""
            want = ["one", "other"] if code == "en" else FORMS.get(code.split("_")[0], ["one", "other"])
            return {f: named(forms.get(f) or forms.get("other", ""), e["names"]) for f in want if forms.get(f) or forms.get("other")}
        if isinstance(t, dict):
            t = t.get("other", "")
        return named(t, e["names"]) if t else ""

    en_new = {e["key"]: translated(e, english, {}, "en") for english, e in entries.items()}
    report = [f"{target}: {len(entries)} texts to keys, {len(changed)} files", *[f"  by hand: {b}" for b in by_hand]]
    if DRY:
        print("\n".join(report))
        for english, e in list(entries.items())[:400]:
            print(f"  {ns}.{e['key']}: {json.dumps(en_new[e['key']], ensure_ascii=False)}")
        return
    for path, text in changed.items():
        path.write_text(text, encoding="utf-8")
    if target == "bar":
        for code, strings in langs.items():
            text = dict((existing.get(code) or {}).get("text") or {})
            made = dict((existing.get(code) or {}).get("from") or {})
            for english, e in entries.items():
                v = translated(e, english, strings, code)
                text[e["key"]] = v if (v or code != "en") else english
                if v and code != "en":
                    made[e["key"]] = source_hash(en_new[e["key"]])
            write_bar_block(ROOT / "languages" / f"{code}.json", text, made if code != "en" else None)
    else:
        folder.mkdir(exist_ok=True)
        for code, strings in langs.items():
            old = existing.get(code) or {}
            text = dict(old.get("text") or {})
            made = dict(old.get("from") or {})
            strings = {**strings, **(old.get("strings") or {})}        # (the pill's own old words win)
            for english, e in entries.items():
                v = translated(e, english, strings, code)
                text[e["key"]] = v
                if v and code != "en":
                    made[e["key"]] = source_hash(en_new[e["key"]])
            name = needs.loads((ROOT / "languages" / f"{code}.json").read_text(encoding="utf-8")).get("name", code)
            head = (f"// The {target} pill's text in English: where every text starts (keys: languages/README.md).\n" if code == "en" else
                    f"// The {target} pill's text in {name}. Missing or \"\": the English (en.json). \"from\": devtools/lang-check.py.\n")
            out = {"text": text}
            if code != "en":
                out["from"] = made
            (folder / f"{code}.json").write_text(head + json.dumps(out, ensure_ascii=False, indent=4) + "\n", encoding="utf-8")
    moved = set(entries)
    prune(moved)
    print("\n".join(report))


def block_span(src, name):
    """where "name": { … } is in a language file's text (strings and comments respected), or None"""
    m = re.search(r'\n(\s*)"' + name + r'"\s*:\s*\{', src)
    if not m:
        return None
    i, depth, n = m.end() - 1, 0, len(src)
    while i < n:
        c = src[i]
        if c == '"':
            i += 1
            while src[i] != '"':
                i += 2 if src[i] == "\\" else 1
        elif src.startswith("//", i):
            i = src.find("\n", i)
            continue
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                end = i + 1
                if src[end:end + 1] == ",":
                    end += 1
                return m.start() + 1, end
        i += 1
    return None


def write_bar_block(path, text, made):
    """the bar's language file: its "text" (and "from") blocks written, the rest of the file as it is"""
    src = path.read_text(encoding="utf-8")
    for name, value in (("text", text), ("from", made)):
        if value is None:
            continue
        body = json.dumps(value, ensure_ascii=False, indent=4).replace("\n", "\n    ")
        block = f'    "{name}": {body},'
        span = block_span(src, name)
        if span:
            src = src[:span[0]] + block + src[span[1]:]
        else:
            at = block_span(src, "strings")
            at = at[0] if at else src.rstrip().rfind("}")
            src = src[:at] + block + "\n" + src[at:]
    path.write_text(src, encoding="utf-8")
    needs.loads(path.read_text(encoding="utf-8"))          # (still reads)


def code_strings():
    found = set()
    for p in ROOT.rglob("*"):
        if p.suffix not in (".qml", ".py", ".sh", ".js") and not p.name.endswith("Config.json"):
            continue
        rel = p.relative_to(ROOT).as_posix()
        if rel.startswith((".git/", "languages/", "tests/", "demo/", ".claude/")) or "__pycache__" in rel or not p.is_file():
            continue
        src = p.read_text(encoding="utf-8", errors="replace")
        for m in re.findall(r'"((?:[^"\\\n]|\\.)*)"', src):
            try:
                found.add(json.loads('"' + m + '"'))
            except ValueError:
                found.add(m)
        found.update(re.findall(r"'((?:[^'\\\n]|\\.)*)'", src))
        if p.name.endswith("Config.json"):          # (a pill's description: its first comment line)
            found.update(l.lstrip("/ ").strip() for l in src.split("\n") if l.startswith("//"))
    return found


def prune(moved):
    """the moved English out of the bar's "strings", where no code says it any more (one entry a line)"""
    used = code_strings()
    for f in sorted((ROOT / "languages").glob("*.json")):
        src = f.read_text(encoding="utf-8")
        strings = needs.loads(src).get("strings", {})
        gone = {k for k in strings if k in moved and k not in used}
        if not gone:
            continue
        kept = []
        lines = src.split("\n")
        i = 0
        while i < len(lines):
            line = lines[i]
            m = re.match(r'\s*("(?:[^"\\]|\\.)*")\s*:', line)
            if m and json.loads(m.group(1)) in gone and m.start() >= 0:
                if line.count("{") > line.count("}"):         # an entry over several lines: to its end
                    while i < len(lines) and not re.match(r"\s*\},?\s*$", lines[i]):
                        i += 1
                i += 1
                continue
            kept.append(line)
            i += 1
        f.write_text("\n".join(kept), encoding="utf-8")
        needs.loads(f.read_text(encoding="utf-8"))
    print(f"  pruned from the bar's strings: up to {len(moved)} each")


if __name__ == "__main__":
    main()
