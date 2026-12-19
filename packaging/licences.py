#!/usr/bin/env python3
"""The licences' texts of the crates in the programs, which have to come along with them. Each text once, with the crates it's
for. Run in the repository, after `cargo fetch`.

    packaging/licences.py >crates.txt
"""
import json
import subprocess
import sys
from pathlib import Path

NAMES = ("licen[cs]e*", "copying*", "notice*", "unlicense*", "copyright*")


def crates():
    """Those that end up in the programs: what's needed to run, not to build."""
    host = subprocess.run(["rustc", "--print", "host-tuple"], check=True, capture_output=True, text=True).stdout.strip()
    said = subprocess.run(["cargo", "metadata", "--format-version=1", "--locked", "--offline", "--filter-platform", host],
                          check=True, capture_output=True, text=True).stdout
    said = json.loads(said)
    every = {package["id"]: package for package in said["packages"]}
    needs = {node["id"]: [dep["pkg"] for dep in node["deps"] if any(kind["kind"] is None for kind in dep["dep_kinds"])]
             for node in said["resolve"]["nodes"]}
    found, left = set(), list(said["workspace_members"])
    while left:
        package = left.pop()
        if package not in found:
            found.add(package)
            left += needs[package]
    return sorted((every[package] for package in found - set(said["workspace_members"])), key=lambda p: p["name"])


def main():
    texts, without = {}, []
    for crate in crates():
        name, folder = f"{crate['name']} {crate['version']}", Path(crate["manifest_path"]).parent
        files = sorted({file for pattern in NAMES for file in folder.glob(pattern, case_sensitive=False) if file.is_file()})
        for file in files:
            texts.setdefault(file.read_text(encoding="utf-8", errors="replace").strip(), []).append(name)
        if not files:
            without.append(f"{name}: {crate['license'] or 'no licence named'}, {crate['repository'] or ''}")
    for text, names in texts.items():
        print(f"{'=' * 80}\n{', '.join(sorted(set(names)))}\n{'=' * 80}\n\n{text}\n")
    if without:
        print(f"{'=' * 80}\nWithout a text of their own:\n{'=' * 80}\n")
        print("\n".join(without))
    print(f"{len(texts)} texts; {len(without)} crates without one", file=sys.stderr)


if __name__ == "__main__":
    main()
