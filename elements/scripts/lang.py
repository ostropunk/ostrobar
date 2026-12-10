"""Text in the bar's language for every Python script of the bar: the install helper, the setups,
the pills' scripts and Python pills (ostrobar.py's Pill.t and Pill.n hand over to this). The same
files as the bar's L.t: a pill's own languages/<code>.json first (pills/<name>/languages/, found from
the script's own path), then the bar's languages/<code>.json, "strings". The text is written in
English in the code; anything a language doesn't translate (missing or "") shows in English.

    from lang import tr, n
    print(tr("Nothing missing."))           # "Inget saknas." with "language": "sv"
    tr("Stop %1 now?", "dunst")             # %1, %2 …: filled in from the arguments
    n({"one": "%1 disk", "other": "%1 disks"}, 3)   # a number's text in the language's form (as L.n)

A script behind a pill rather hands data to the pill and lets it say it (L.t); this is for text a
script shows itself (a terminal, a notification it sends, a setup's questions).

Which language: OSTROBAR_LANG if it's set (the bar passes its own to what it starts), else your
config's "language", else the system's (LANG=sv_SE.UTF-8 → sv, when languages/ has it), else English.
use(code) switches, e.g. once the installer's language question is answered.
devtools/lang-check.py finds every call of tr and lists what a language lacks.
"""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))     # (run as a script with -I too)
import needs  # noqa: E402

_lang = None
_strings = None
_pack = None


def current():
    """the language in use: a file name in languages/ ("sv", "en", …)"""
    global _lang
    if _lang is None:
        want = os.environ.get("OSTROBAR_LANG", "")
        if not want:
            try:
                own = sudo_user_config() or needs.user_config_path()
                want = needs.parse(own).get("language", "") if own.exists() else ""
            except (OSError, ValueError):
                want = ""
        if not want:
            want = system_language()
        _lang = want if re.fullmatch(r"[A-Za-z][A-Za-z_-]*", want or "") else "en"
    return _lang


def sudo_user_config():
    """run with sudo (a pill's install.sh as root): the config of whoever ran sudo, not root's"""
    user = os.environ.get("SUDO_USER", "")
    if os.geteuid() != 0 or not user or user == "root":
        return None
    try:
        import pwd
        return Path(pwd.getpwnam(user).pw_dir) / ".config" / "ostrobar" / "config.json"
    except (KeyError, ImportError):
        return None


def pill_config_text(pill, part, english):
    """a pill's words from its <Name>Config.json (part: "about", "gives", "extra.weather.now") in the
    bar's language: its languages/<code>.json "config.<part>", else the English given (as L.pillConfig)"""
    t = texts(pill, current()).get("config." + part)
    return t if isinstance(t, str) and t else english


def system_language():
    """the system's language (LANG, LC_ALL …) when languages/ has a file for it, else English"""
    for var in ("LC_ALL", "LC_MESSAGES", "LANG"):
        code = os.environ.get(var, "").split("_")[0].split(".")[0]
        if code and code not in ("C", "POSIX"):
            return code if (needs.HERE / "languages" / f"{code}.json").exists() else "en"
    return "en"


def use(code):
    """switch to this language from now on (a name that isn't a file in languages/ → English)"""
    global _lang, _strings, _pack
    code = code if re.fullmatch(r"[A-Za-z][A-Za-z_-]*", code or "") else "en"
    _lang, _strings, _pack = code, None, None
    os.environ["OSTROBAR_LANG"] = code      # and the scripts started from here (the pills' setups)


def pill_folder(script=None):
    """the pill a script belongs to (sys.argv[0] by default): pills/<name>/ for one in the bar's
    folder, else (a pill of your own elsewhere) the script's folder if it has a languages/; or None"""
    try:
        path = Path(script or sys.argv[0]).resolve()
    except (OSError, RuntimeError):
        return None
    try:
        rel = path.relative_to((needs.HERE / "pills").resolve())
        return needs.HERE / "pills" / rel.parts[0] if len(rel.parts) > 1 else None
    except ValueError:
        return path.parent if (path.parent / "languages").is_dir() else None


def pack():
    """the language file of the bar in use (its "strings", "decimal", "console" …), {} if none"""
    global _pack
    if _pack is None:
        try:
            _pack = needs.parse(needs.HERE / "languages" / f"{current()}.json")
        except (OSError, ValueError):
            _pack = {}
    return _pack


def strings():
    """the bar's strings with the pill's own over them (the pill's win)"""
    global _strings
    if _strings is None:
        # the text console has no font for some scripts (a language's "console": false): English there
        if os.environ.get("TERM") == "linux" and pack().get("console") is False:
            _strings = {}
            return _strings
        _strings = dict(pack().get("strings", {}))
        pill = pill_folder()
        if pill:
            try:
                _strings.update(needs.parse(pill / "languages" / f"{current()}.json").get("strings", {}))
            except (OSError, ValueError):
                pass
    return _strings


KEY = re.compile(r"^([a-z][A-Za-z0-9]*)\.([A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)$")
_texts = {}          # (pill or "bar", language) → that file's "text"
_warned = set()


def texts(ns, code):
    """the "text" of a pill's languages/<code>.json ("bar": the bar's languages/<code>.json), {} if none"""
    if (ns, code) not in _texts:
        if ns == "bar":
            folder = needs.HERE / "languages"
        else:
            folder = needs.HERE / "pills" / ns / "languages"
            own = pill_folder()
            if own and own.name == ns:              # (a pill of your own, run from where it is)
                folder = own / "languages"
        try:
            _texts[(ns, code)] = needs.parse(folder / f"{code}.json").get("text") or {}
        except (OSError, ValueError):
            _texts[(ns, code)] = {}
    return _texts[(ns, code)]


def by_key(s, vars):
    """a text by its key ("mail.notification.reply_placeholder"), as the bar's L.t: the language's
    file, then the pill's en.json, else the key (and a warning on stderr, once)"""
    ns, key = KEY.match(s).groups()
    code = current()
    e = texts(ns, code).get(key) if code != "en" else None
    if e in (None, "", {}):
        e, code = texts(ns, "en").get(key), "en"
    if e in (None, ""):
        if s not in _warned:
            _warned.add(s)
            where = "languages" if ns == "bar" else f"pills/{ns}/languages"
            print(f'text: "{s}" isn\'t in {where}/en.json', file=sys.stderr)
        return s
    if isinstance(e, dict):
        e = e.get(plural_of(code, vars.get("count", 0))) or e.get("other") or s
    return fill(str(e), vars)


def fill(r, vars):
    """{name} → vars["name"]; a number with decimals as the language writes it ("2,4")"""
    def one(m):
        if m.group(1) not in vars:
            return m.group(0)
        v = vars[m.group(1)]
        if isinstance(v, float) and not v.is_integer():
            return f"{v:.1f}".replace(".", pack().get("decimal") or ".")
        return str(int(v)) if isinstance(v, float) else str(v)
    return re.sub(r"\{(\w+)\}", one, r)


def tr(s, *args, **vars):
    """s in the language in use. A key ("updates.notification.count", count=3; name="Ann" fills
    {name}): the pill's own text (by_key). Else the English text itself (before the keys): %1, %2 …
    replaced by args."""
    if KEY.match(s):
        return by_key(s, vars)
    r = strings().get(s) or s
    if isinstance(r, dict):                 # a plural entry (n): its "other" form
        r = r.get("other") or s
    for i, a in enumerate(args, 1):
        r = r.replace(f"%{i}", str(a))
    return r


def plural_of(lang, count):
    """which form a whole number takes in a language (CLDR's rules): the same as the bar's
    elements/L.qml pluralOf (tests/plural_test.py keeps the two the same)"""
    i, lang = int(abs(count)), (lang or "en").split("_")[0].split("-")[0]
    if lang == "ja":
        return "other"
    if lang == "fr":
        return "one" if i <= 1 else "other"
    if lang == "is":
        return "one" if i % 10 == 1 and i % 100 != 11 else "other"
    if lang == "pl":
        return "one" if i == 1 else "few" if 2 <= i % 10 <= 4 and not 12 <= i % 100 <= 14 else "many"
    if lang == "ro":
        return "one" if i == 1 else "few" if i == 0 or 2 <= i % 100 <= 19 else "other"
    return "one" if i == 1 else "other"


def n(forms, count, *args):
    """A text with a number, in the form the language uses for it, as the bar's L.n:
    n({"one": "%1 disk", "other": "%1 disks"}, 3). %1 is the number (with decimals as the language
    writes them), %2 … the rest. A language file translates it under its "other" text as an object
    of forms ({"one": …, "few": …, "many": …, "other": …}: languages/README.md)."""
    e = strings().get(forms["other"])
    form = plural_of(current(), count)
    if isinstance(e, dict):
        r = e.get(form) or e.get("other") or forms["other"]
    else:
        r = e or forms.get(form) or forms["other"]
    shown = str(int(count)) if float(count).is_integer() else f"{count:.1f}".replace(".", pack().get("decimal") or ".")
    for i, a in enumerate((shown,) + args, 1):
        r = r.replace(f"%{i}", str(a))
    return r


def reply(a):
    """a [Y/n] answer: True for yes, False for no, None for neither. English y/yes/n/no always work,
    and the letters the language's own hint shows ("[J/n]" → j and n; "[O/n]" → o and n)."""
    a = a.strip().lower()
    yes, no = {"y", "yes", "j", "ja"}, {"n", "no", "nej"}
    hy, hn = tr("[Y/n]"), tr("[y/N]")
    if len(hy) == 5 and len(hn) == 5:
        yes.add(hy[1].lower()); no.add(hn[3].lower())
    return True if a in yes else False if a in no else None


def answer(prompt, default="", end=": "):
    """a line typed in (the setups); nothing typed or no more input (piped) → default"""
    try:
        a = input(f"{prompt}{f' [{default}]' if default else ''}{end}").strip()
    except EOFError:
        print()
        a = ""
    return a or default


def ask(question, default=True):
    """a [Y/n] question (the setups): True or False; Enter → default"""
    a = answer(f"{question} {tr('[Y/n]') if default else tr('[y/N]')}", end=" ").lower()
    return default if not a else reply(a) is True


if __name__ == "__main__":
    # for a shell script: python3 -I elements/scripts/lang.py say KEY [name=value …]
    # prints the text (as tr: the language's file, the pill's en.json, else the key)
    if len(sys.argv) >= 3 and sys.argv[1] == "say":
        def value(v):
            try:
                return int(v)
            except ValueError:
                try:
                    return float(v)
                except ValueError:
                    return v
        print(tr(sys.argv[2], **{k: value(v) for k, v in (a.split("=", 1) for a in sys.argv[3:] if "=" in a)}))
    else:
        print("lang.py say KEY [name=value …]", file=sys.stderr)
        sys.exit(2)
