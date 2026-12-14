"""What addevent.py, editevent.py and delevent.py share: where the synced calendars are, finding an
event's file, syncing a calendar with its server (vdirsyncer), the local time zone, the JSON answer."""
import configparser
import glob
import json
import os
import subprocess
import sys
import zoneinfo
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "elements", "scripts"))
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)

ROOT = os.path.expanduser("~/.local/share/calendars")


def out(**o):
    """the answer for the calendar pill, and done"""
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def event_files(uid):
    """The .ics files holding this UID: <uid>.ics (written by addevent.py), else those whose UID
    line says it (Google's files aren't named after it; long lines are folded: unfold first)."""
    named = glob.glob(os.path.join(ROOT, "*", glob.escape(uid) + ".ics"))
    if named:
        return named
    want = b"\nUID:" + uid.encode()
    found = []
    for p in glob.glob(os.path.join(ROOT, "*", "*.ics")):
        try:
            with open(p, "rb") as f:
                data = f.read()
        except OSError:
            continue
        flat = b"\n" + data.replace(b"\r\n", b"\n").replace(b"\n ", b"").replace(b"\n\t", b"")
        i = flat.find(want)
        if i >= 0 and flat[i + len(want):i + len(want) + 1] in (b"\n", b""):
            found.append(p)
    return found


def vdirsyncer_config():
    """where vdirsyncer reads its config (in its own order), or None"""
    if os.environ.get("VDIRSYNCER_CONFIG"):
        return os.environ["VDIRSYNCER_CONFIG"]
    xdg = str(paths.home("config"))
    for p in (os.path.expanduser("~/.vdirsyncer/config"), os.path.join(xdg, "vdirsyncer", "config")):
        if os.path.isfile(p):
            return p
    return None


def pairs():
    """The vdirsyncer pairs that sync into ROOT: those with a storage whose path is it (the calendar
    setup names its pair "calendar"; a config of your own may name it anything). All pairs if none says."""
    conf = configparser.ConfigParser(interpolation=None)
    try:
        conf.read(vdirsyncer_config() or [])
    except configparser.Error:
        return []

    def value(section, key):        # vdirsyncer's values are JSON ("~/.local/share/calendars/", ["from a"])
        try:
            return json.loads(conf.get(section, key, fallback="null"))
        except ValueError:
            return None

    def into_root(pair):
        for side in ("a", "b"):
            path = value(f"storage {value(f'pair {pair}', side)}", "path")
            if isinstance(path, str) and os.path.normpath(os.path.expanduser(path)) == os.path.normpath(ROOT):
                return True
        return False
    found = [s.split(None, 1)[1] for s in conf.sections() if s.startswith("pair ")]
    return [p for p in found if into_root(p)] or found


def sync(collections):
    """sync these calendars (folder names) with their server now, blocking (OSTROBAR_NO_SYNC: not).
    A failed sync is told on stderr (the bar's log); the change goes on (the next timed sync takes it)."""
    if os.environ.get("OSTROBAR_NO_SYNC"):
        return
    through = pairs()
    for col in collections:
        for pair in through:
            try:
                r = subprocess.run(["vdirsyncer", "sync", f"{pair}/{col}"], timeout=120,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
                failed = r.returncode != 0 and ((r.stderr.strip().splitlines() or ["?"])[-1])
            except (OSError, subprocess.TimeoutExpired) as e:
                failed = str(e)
            if failed:
                print(f"calendar: vdirsyncer sync {pair}/{col} failed: {failed}", file=sys.stderr)


def collection(path):
    """the calendar (folder name) an event's file is in"""
    return os.path.basename(os.path.dirname(path))


def local_zone():
    """This computer's zone, by name (an event written in it keeps its hour across summer time): $TZ,
    else /etc/localtime's link, else /etc/timezone; UTC when none names one (the right moment still,
    not another country's hour)."""
    link = os.path.realpath("/etc/localtime")
    names = [os.environ.get("TZ", "").lstrip(":").split("zoneinfo/")[-1],
             link.split("zoneinfo/")[-1] if "zoneinfo/" in link else ""]
    try:
        names.append(open("/etc/timezone").read().strip())
    except OSError:
        pass
    for name in filter(None, names):
        try:
            return zoneinfo.ZoneInfo(name)
        except (zoneinfo.ZoneInfoNotFoundError, ValueError):
            continue
    return zoneinfo.ZoneInfo("UTC")
