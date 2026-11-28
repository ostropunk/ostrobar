"""The install helper's and the setups' text in the bar's language, from the same files as the bar
(languages/<code>.json "strings", what L.t reads). The text is written in English in the code;
anything a language doesn't translate (missing or "") shows in English.

    from lang import tr
    print(tr("Nothing missing."))           # "Inget saknas." with "language": "sv"
    tr("Stop %1 now?", "dunst")             # %1, %2 …: filled in from the arguments

Which language: OSTROBAR_LANG if it's set (the bar passes its own to what it starts), else your
config's "language", else the system's (LANG=sv_SE.UTF-8 → sv, when languages/ has it), else English.
use(code) switches, e.g. once the installer's language question is answered.
devtools/lang-check.py finds every call of tr and lists what a language lacks.
"""
import os
import re

import needs

_lang = None
_strings = None


def current():
    """the language in use: a file name in languages/ ("sv", "en", …)"""
    global _lang
    if _lang is None:
        want = os.environ.get("OSTROBAR_LANG", "")
        if not want:
            try:
                own = needs.user_config_path()
                want = needs.parse(own).get("language", "") if own.exists() else ""
            except (OSError, ValueError):
                want = ""
        if not want:
            want = system_language()
        _lang = want if re.fullmatch(r"[A-Za-z][A-Za-z_-]*", want or "") else "en"
    return _lang


def system_language():
    """the system's language (LANG, LC_ALL …) when languages/ has a file for it, else English"""
    for var in ("LC_ALL", "LC_MESSAGES", "LANG"):
        code = os.environ.get(var, "").split("_")[0].split(".")[0]
        if code and code not in ("C", "POSIX"):
            return code if (needs.HERE / "languages" / f"{code}.json").exists() else "en"
    return "en"


def use(code):
    """switch to this language from now on (a name that isn't a file in languages/ → English)"""
    global _lang, _strings
    _lang, _strings = code, None
    os.environ["OSTROBAR_LANG"] = code      # and the scripts started from here (the pills' setups)


def strings():
    global _strings
    if _strings is None:
        try:
            pack = needs.parse(needs.HERE / "languages" / f"{current()}.json")
        except (OSError, ValueError):
            pack = {}
        # the text console has no font for some scripts (a language's "console": false): English there
        _strings = {} if os.environ.get("TERM") == "linux" and pack.get("console") is False else pack.get("strings", {})
    return _strings


def tr(s, *args):
    """s in the language in use; %1, %2 … replaced by args"""
    r = strings().get(s) or s
    if isinstance(r, dict):                 # a plural entry (the bar's L.n): its "other" form
        r = r.get("other") or s
    for i, a in enumerate(args, 1):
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
