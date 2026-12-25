#!/usr/bin/env python3
"""Collects the licence texts of the crates that the programs contain. The licences require that the texts come with the programs.

Each text is written once, with a list of the crates that it applies to. Run it in the repository, after `cargo fetch`.

    packaging/licences.py >crates.txt
"""
import json
import subprocess
import sys
from pathlib import Path

NAMES = ("licen[cs]e*", "copying*", "notice*", "unlicense*", "copyright*")


def cargo_output(*command):
    return subprocess.run(["cargo", *command, "--locked", "--offline"], check=True, capture_output=True, text=True).stdout


def crates():
    """Returns the crates that end up in the programs, without those that are only used to build them."""
    tree = cargo_output("tree", "--workspace", "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
    included_crates = {tuple(line.split()[:2]) for line in tree.splitlines() if line and "(/" not in line}
    # cargo has only fetched the crates for this platform.
    host = subprocess.run(["rustc", "--print", "host-tuple"], check=True, capture_output=True, text=True).stdout.strip()
    all_packages = json.loads(cargo_output("metadata", "--format-version=1", "--filter-platform", host))["packages"]
    return sorted((package for package in all_packages if (package["name"], f"v{package['version']}") in included_crates), key=lambda package: package["name"])


def main():
    texts, without_text = {}, []
    for crate in crates():
        name, folder = f"{crate['name']} {crate['version']}", Path(crate["manifest_path"]).parent
        files = sorted({file for pattern in NAMES for file in folder.glob(pattern, case_sensitive=False) if file.is_file()})
        for file in files:
            texts.setdefault(file.read_text(encoding="utf-8", errors="replace").strip(), []).append(name)
        if not files:
            without_text.append(f"{name}: {crate['license'] or 'no licence named'}, {crate['repository'] or ''}")
    for text, names in texts.items():
        print(f"{'=' * 80}\n{', '.join(sorted(set(names)))}\n{'=' * 80}\n\n{text}\n")
    if without_text:
        print(f"{'=' * 80}\nWithout a text of their own:\n{'=' * 80}\n")
        print("\n".join(without_text))
    print(f"{len(texts)} texts; {len(without_text)} crates without one", file=sys.stderr)


if __name__ == "__main__":
    main()
