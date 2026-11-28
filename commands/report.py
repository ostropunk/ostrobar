#!/usr/bin/env python3
"""What a bug report needs, ready to paste:  python3 commands/report.py

The versions (ostrobar, Quickshell, Hyprland, Python, the system), the theme, the language and the
pills on the bar, what commands/check.py finds missing, the config's problems, and the warnings and
errors from the bar's log. Your home folder shows as ~ and mail addresses as <address>; read it
through before you post it all the same.
"""
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "elements" / "scripts"))
import needs  # noqa: E402

HERE = needs.HERE
LOG_LINES = 40


def out(*cmd):
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
        return r.stdout.strip() if r.returncode == 0 else ""
    except (OSError, subprocess.TimeoutExpired):
        return ""


def private(text):
    text = text.replace(str(Path.home()), "~")
    return re.sub(r"[\w.+-]+@[\w-]+(\.[\w-]+)+", "<address>", text)


def os_name():
    try:
        for line in Path("/etc/os-release").read_text().splitlines():
            if line.startswith("PRETTY_NAME="):
                return line.split("=", 1)[1].strip('"')
    except OSError:
        pass
    return "?"


def main():
    qs = ["qs", "-p", str(HERE)]
    try:
        config = needs.load_config()
        pills = ", ".join(needs.used_pills(config)) or "none"
        # the running bar's (a switch in ⚙ is remembered over config.json), else the config's
        theme = out(*qs, "ipc", "call", "theme", "get") or config.get("theme", "?")
        lang = out(*qs, "ipc", "call", "lang", "get") or config.get("language", "?")
    except Exception as e:
        pills, theme, lang = f"config can't be read: {e}", "?", "?"

    first = lambda s: s.splitlines()[0] if s else "?"
    lines = [
        "## Versions",
        f"- ostrobar: {out('git', '-C', str(HERE), 'describe', '--tags', '--always', '--dirty') or 'not a git clone'}",
        f"- Quickshell: {first(out('qs', '--version'))}",
        f"- Hyprland: {' '.join(first(out('Hyprland', '--version')).split()[:2])}",
        f"- Python: {sys.version.split()[0]}",
        f"- System: {os_name()}, kernel {out('uname', '-r') or '?'}",
        "",
        "## Setup",
        f"- Theme: {theme}, language: {lang}",
        f"- Pills on the bar: {pills}",
    ]

    missing = subprocess.run([sys.executable, str(HERE / "commands/check.py")], capture_output=True, text=True)
    lines += ["", "## Missing (commands/check.py)", "```", (missing.stdout.strip() if missing.returncode else "nothing"), "```"]

    problems = out(*qs, "ipc", "call", "config", "problems") or "the bar isn't running"
    lines += ["", "## Config problems", "```", problems, "```"]

    log = re.sub(r"\x1b\[[0-9;]*m", "", out(*qs, "log"))
    bad = {}                 # the same line again counts, at its last place
    for line in log.splitlines():
        if re.match(r"\s*(WARN|ERROR|CRIT|FATAL)", line):
            line = re.sub(r"0x[0-9a-f]{6,}", "0x…", line.strip())
            bad[line] = bad.pop(line, 0) + 1
    bad = [f"{line}  (×{n})" if n > 1 else line for line, n in bad.items()]
    lines += ["", f"## Log: warnings and errors (the last {LOG_LINES})", "```",
              "\n".join(bad[-LOG_LINES:]) or ("none" if log else "no log (is the bar running?)"), "```"]

    print(private("\n".join(lines)), flush=True)
    print("\n(Read it through before you post it: the log can name your files and apps.)", file=sys.stderr)


if __name__ == "__main__":
    main()
