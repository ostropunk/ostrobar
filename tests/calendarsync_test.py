"""The calendar's sync before and after a change (pills/calendar/scripts/calendars.py sync()): it
syncs through the vdirsyncer pair that holds ~/.local/share/calendars, whatever it's called: the
calendar setup's own ("calendar"), or a config of your own ("google", next to other pairs), and a
failed sync is told, not hidden.
    python3 tests/calendarsync_test.py      (exit 1 on a failure)
Runs sync() in a throwaway home with a stand-in vdirsyncer that writes down how it was called."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

BAR = Path(__file__).resolve().parents[1]
SCRIPTS = BAR / "pills" / "calendar" / "scripts"
sys.path.insert(0, str(SCRIPTS))
import setup  # noqa: E402  (its vdir_text: the config the calendar setup writes)

bad = 0


def check(name, ok, extra=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f"  ({extra})" if not ok and extra else ""))
    bad += not ok


def run(config, fail=False):
    """sync(["work"]) with this vdirsyncer config: (the vdirsyncer calls, stderr)"""
    with tempfile.TemporaryDirectory() as home:
        home = Path(home)
        if config is not None:
            (home / ".config" / "vdirsyncer").mkdir(parents=True)
            (home / ".config" / "vdirsyncer" / "config").write_text(config)
        (home / "bin").mkdir()
        calls = home / "calls"
        fake = home / "bin" / "vdirsyncer"
        fake.write_text(f'#!/bin/sh\necho "$*" >> {calls}\n'
                        + ('echo "error: the server said no" >&2; exit 1\n' if fail else "exit 0\n"))
        fake.chmod(0o755)
        env = {"HOME": str(home), "PATH": f"{home / 'bin'}:{os.environ['PATH']}"}
        r = subprocess.run([sys.executable, "-I", "-c",
                            f"import sys; sys.path.insert(0, {str(SCRIPTS)!r}); import calendars; calendars.sync(['work'])"],
                           env=env, capture_output=True, text=True, timeout=60)
        return (calls.read_text().split("\n")[:-1] if calls.exists() else []), r.stderr


remote = 'type = "caldav"\nurl = "https://example.org/dav/"\nusername = "me"\npassword.fetch = ["command", "true"]\n'
calls, _ = run(setup.vdir_text(remote))
check("the calendar setup's own config: its pair \"calendar\"", calls == ["sync calendar/work"], calls)

own = """[general]
status_path = "~/.local/share/vdirsyncer/status/"

[pair contacts]
a = "contacts_remote"
b = "contacts_local"
collections = ["from a"]

[storage contacts_remote]
type = "carddav"
url = "https://example.org/card/"

[storage contacts_local]
type = "filesystem"
path = "~/.local/share/contacts/"
fileext = ".vcf"

[pair google]
a = "google_remote"
b = "google_local"
collections = ["from a"]

[storage google_remote]
type = "google_calendar"

[storage google_local]
type = "filesystem"
path = "~/.local/share/calendars"
fileext = ".ics"
"""
calls, _ = run(own)
check("a config of your own: the pair into ~/.local/share/calendars, not the others", calls == ["sync google/work"], calls)

calls, _ = run(own.replace("~/.local/share/calendars", "~/somewhere/else"))
check("no pair says where: every pair", sorted(calls) == ["sync contacts/work", "sync google/work"], calls)

calls, err = run(setup.vdir_text(remote), fail=True)
check("a failed sync is told on stderr", "vdirsyncer sync calendar/work failed: error: the server said no" in err, err.strip())

calls, _ = run(None)
check("no vdirsyncer config: nothing synced", calls == [], calls)
sys.exit(1 if bad else 0)
