#!/usr/bin/env python3
"""An f-string's own quote inside its { } (f"{tr("x.y")}"): Python reads it only from 3.12 on, and
before that the whole script fails to start. Every .py of the bar, tokenized.
    python3 tests/fstring_test.py      (exit 1 on a find)
Found one: the inner string in the other quote, f"{tr('x.y')}".
"""
import io
import os
import sys
import tokenize

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def clash(inner, outer):
    """the inner string would end the outer one before 3.12 (a triple-quoted outer takes a lone quote)"""
    return inner.startswith(outer[:3]) if outer[:3] in ('"""', "'''") else inner[0] == outer[0]


def finds(path):
    """(line, text) of each string inside an f-string that uses that f-string's quote"""
    out, quotes = [], []
    src = open(path, encoding="utf-8").read()
    try:
        tokens = list(tokenize.generate_tokens(io.StringIO(src).readline))
    except (tokenize.TokenError, SyntaxError):
        return out
    for tok in tokens:
        name = tokenize.tok_name[tok.type]
        if name == "FSTRING_START":
            q = tok.string.lstrip("rRfFbB")
            if quotes and clash(q, quotes[-1]):
                out.append((tok.start[0], tok.line.strip()))
            quotes.append(q)
        elif name == "FSTRING_END":
            quotes.pop()
        elif name == "STRING" and quotes:
            q = tok.string.lstrip("rRuUbB")
            if clash(q, quotes[-1]):
                out.append((tok.start[0], tok.line.strip()))
    return out


def main():
    if sys.version_info < (3, 12):
        print("skip (python < 3.12 reads an f-string as one token: run it with a newer one)")
        return
    bad = 0
    for top, dirs, names in os.walk(ROOT):
        dirs[:] = [d for d in dirs if not d.startswith(".") and d not in ("node_modules", "__pycache__")]
        for name in names:
            if name.endswith(".py"):
                path = os.path.join(top, name)
                for line, text in finds(path):
                    print(f"FAIL {os.path.relpath(path, ROOT)}:{line}: the f-string's own quote inside it: {text[:100]}")
                    bad += 1
    print("ok   no f-string has its own quote inside" if not bad else f"\n{bad} found")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
