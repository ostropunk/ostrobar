#!/usr/bin/env python3
"""Symbols for the launcher (Launcher.qml), read from rofimoji's data files: ~18 000 emoji,
kaomoji, symbols and Nerd Font glyphs. Emoji have their names in the bar's language too, where GTK 3
has them (/usr/share/gtk-3.0/emoji/<lang>.gresource: CLDR's names, about 1 900 emoji in sv, da, nb,
fi, de, pl, it, es, fr, pt, ja …): shown and said in it, found by its words and the English ones.

  symbols.py          prints them all as one JSON array: [[char, name, keywords, group], …]
  symbols.py serve [--lang sv]
                      keeps them here and answers searches, one JSON line each way:
                        in:  {"id": 3, "tab": "emoji", "q": "heart", "limit": 1500, "recent": ["❤"]}
                        out: {"id": 3, "rows": [[char, name, group], …]}
                      The bar starts it when a symbol tab is picked and stops it a while after the
                      launcher closes: the symbols never sit in the bar's own memory.
  group: "emoji" · "kaomoji" · "symbol" · "nerd"
"""
import importlib.util
import json
import re
import sys
from pathlib import Path

SYMBOL_FILES = [
    "arrows", "currency_symbols", "general_punctuation", "latin-1_supplement",
    "letterlike_symbols", "superscripts_and_subscripts", "number_forms", "math",
    "greek_and_coptic", "geometric_shapes", "miscellaneous_symbols",
    "miscellaneous_technical", "dingbats", "enclosed_alphanumerics", "box_drawing",
    "block_elements",
]


def data_dir():
    spec = importlib.util.find_spec("picker")   # rofimoji's package; located, not imported
    if spec and spec.submodule_search_locations:
        d = Path(list(spec.submodule_search_locations)[0]) / "data"
        if d.is_dir():
            return d
    return None


def lines(path):
    try:
        return path.read_text(encoding="utf-8").strip("\n").split("\n")
    except OSError:
        return []


def load():
    d = data_dir()
    if d is None:
        print("rofimoji's data files weren't found (install rofimoji)", file=sys.stderr)
        return []
    out, seen = [], set()

    def add(char, name, keywords, group):
        if not char.strip() or char in seen:
            return
        seen.add(char)
        out.append([char, name, keywords, group])

    # emoji: "😀 grinning face <small>(face, grin, …)</small>"
    for f in sorted(d.glob("emojis_*.csv")):
        if f.stem == "emojis_component":
            continue
        for line in lines(f):
            char, _, rest = line.partition(" ")
            name, _, kw = rest.partition(" <small>(")
            add(char, name.strip(), kw.removesuffix(")</small>").strip(), "emoji")

    # kaomoji: the face can contain spaces, the name is the lowercase words at the end
    for line in lines(d / "kaomoji.csv"):
        m = re.match(r"^(.*?\S)\s+([a-z][a-z '\-]*)$", line)
        if m:
            add(m.group(1), m.group(2), "", "kaomoji")

    for stem in SYMBOL_FILES:
        for line in lines(d / f"{stem}.csv"):
            char, _, name = line.partition(" ")
            add(char, name.strip(), stem.replace("_", " ").replace("-", " "), "symbol")

    for line in lines(d / "nerd_font.csv"):
        char, _, name = line.partition(" ")
        add(char, name.strip(), "nerd font", "nerd")

    return out


def local_names(lang):
    """{emoji: (name, keywords)} in `lang`, from GTK 3's emoji data; {} without it (or without
    Python's GObject bindings: the names stay English)."""
    try:
        from gi.repository import Gio, GLib
    except ImportError:
        return {}
    for code in (lang, lang.split("_")[0]):
        path = Path(f"/usr/share/gtk-3.0/emoji/{code}.gresource")
        if not code or not path.is_file():
            continue
        try:
            res = Gio.Resource.load(str(path))
            data = res.lookup_data(f"/org/gtk/libgtk/emoji/{code}.data", 0)
            rows = GLib.Variant.new_from_bytes(GLib.VariantType("a(ausasu)"), data, False).unpack()
        except Exception:
            return {}
        # (the same emoji with or without its variation selector, U+FE0F)
        return {"".join(chr(c) for c in cps).replace("\ufe0f", ""): (name, " ".join(kw))
                for cps, name, kw, _group in rows if name}
    return {}


# the tabs' groups
TABS = {"emoji": ("emoji",), "symbols": ("symbol", "nerd"), "kaomoji": ("kaomoji",)}


def serve(lang=""):
    local = local_names(lang) if lang and not lang.startswith("en") else {}
    syms = []
    for i, (c, n, kw, g) in enumerate(load()):
        ln, lkw = local.get(c.replace("\ufe0f", ""), ("", "")) if g == "emoji" else ("", "")
        name = ln or n                      # shown and said in the bar's language, where there's one
        syms.append((c, name, g, i, f"{name} {lkw} {n} {kw}".lower(), name.lower()))
    by_char = {s[0]: s for s in syms}
    for line in sys.stdin:
        try:
            req = json.loads(line)
            groups = TABS.get(req.get("tab"), ())
            words = str(req.get("q", "")).lower().split()
            limit = int(req.get("limit", 1500))
            recent = [c for c in req.get("recent", []) if isinstance(c, str)]
        except (ValueError, TypeError):
            continue
        if not words:
            rec = [by_char[c] for c in recent if c in by_char and by_char[c][2] in groups]
            seen = {s[0] for s in rec}
            rows = (rec + [s for s in syms if s[2] in groups and s[0] not in seen])[:limit]
        else:
            # exact name, then recently used, whole-word matches, real Unicode before Nerd Font glyphs
            whole = [re.compile(r"(^|[\s_-])" + re.escape(w)) for w in words]
            recent_set, phrase, hits = set(recent), " ".join(words), []
            for s in syms:
                if s[2] not in groups or not all(w in s[4] for w in words):
                    continue
                score = ((8 if s[5] == phrase else 0) + (4 if s[0] in recent_set else 0)
                         + (2 if all(r.search(s[5]) for r in whole) else 0) + (1 if s[2] != "nerd" else 0))
                hits.append((-score, s[3], s))
                if len(hits) > 4000:
                    break
            hits.sort(key=lambda h: (h[0], h[1]))
            rows = [h[2] for h in hits[:limit]]
        out = {"id": req.get("id"), "rows": [[s[0], s[1], s[2]] for s in rows]}
        sys.stdout.write(json.dumps(out, ensure_ascii=False, separators=(",", ":")) + "\n")
        sys.stdout.flush()


def main():
    if sys.argv[1:2] == ["serve"]:
        args = sys.argv[2:]
        serve(args[args.index("--lang") + 1] if "--lang" in args[:-1] else "")
        return
    json.dump(load(), sys.stdout, ensure_ascii=False, separators=(",", ":"))
    print()


if __name__ == "__main__":
    main()
