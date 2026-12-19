#!/usr/bin/env python3
"""Writes PKGBUILD: a package for the bar, and one for each pill, with what its config says it needs. Run it when a pill is new or
gone, or needs something else (crates/core/tests/packaging.rs says so).

    packaging/arch/make.py
"""
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import pills  # noqa: E402

PILL = """
package_{package}() {{
  pkgdesc={about}
  depends=({needs})
  _pill {pill}
}}
"""


def quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"


def about(pill):
    """One line, in English, without a full stop: as pacman's are."""
    toml = tomllib.loads((pills.REPO / "pills" / pill / "Cargo.toml").read_text(encoding="utf-8"))
    return "ostrobar: " + toml["package"]["description"].rstrip(".")


def main():
    every = pills.pills()
    text = (HERE / "PKGBUILD.in").read_text(encoding="utf-8")
    names = "\n".join(f"  {pills.package(pill)}" for pill in every)
    text = text.replace("@PILLS@", names)
    for pill in every:
        needs = " ".join([f'"{pills.BAR}=$pkgver-$pkgrel"', *pills.needs(pill)])
        text += PILL.format(package=pills.package(pill), about=quoted(about(pill)), needs=needs, pill=pill)
    (HERE / "PKGBUILD").write_text(text, encoding="utf-8")


if __name__ == "__main__":
    main()
