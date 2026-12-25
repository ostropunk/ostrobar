#!/usr/bin/env python3
"""Writes PKGBUILD, with a package for the bar and one for each pill. What a pill needs is read from its config.

Run it when a pill has been added or removed, or needs something else. The test crates/core/tests/packaging.rs fails until you do.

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
  pkgdesc={description}
  depends=({dependencies})
  _pill {pill}
}}
"""


def quoted(text):
    return "'" + text.replace("'", "'\\''") + "'"


def package_description(pill):
    """Returns the pill's description as pacman wants it: one line in English, without a full stop."""
    toml = tomllib.loads((pills.REPO / "pills" / pill / "Cargo.toml").read_text(encoding="utf-8"))
    return "ostrobar: " + toml["package"]["description"].rstrip(".")


def main():
    all_pills = pills.pills()
    text = (HERE / "PKGBUILD.in").read_text(encoding="utf-8")
    names = "\n".join(f"  {pills.package(pill)}" for pill in all_pills)
    text = text.replace("@PILLS@", names)
    for pill in all_pills:
        dependencies = " ".join([f'"{pills.BAR}=$pkgver-$pkgrel"', *pills.dependencies(pill)])
        text += PILL.format(package=pills.package(pill), description=quoted(package_description(pill)), dependencies=dependencies, pill=pill)
    (HERE / "PKGBUILD").write_text(text, encoding="utf-8")


if __name__ == "__main__":
    main()
