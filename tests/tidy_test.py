#!/usr/bin/env python3
"""What grew for as long as you're logged in, or for good, keeps to its bounds:
the forecasts kept by place (weather.py tidy: a week), the mail helper's address book and its
notifications (mail.py: the most used, the newest), and who sent which notification (notif-watch.awk:
every one still told, and the dbus-monitor it started ends with it, however it ends).
    python3 tests/tidy_test.py      (exit 1 on a failure)
"""
import os
import signal
import subprocess
import sys
import tempfile
import time
import types
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(ROOT / p) for p in ("pills/weather/scripts", "pills/mail/scripts", "elements/scripts")]
import mail  # noqa: E402
import weather  # noqa: E402

bad = 0


def check(name, ok, detail=""):
    global bad
    print(f"{'ok  ' if ok else 'FAIL'} {name}" + (f": {detail}" if detail != "" and not ok else ""))
    bad += not ok


with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    # the forecasts
    old = time.time() - 8 * 86400
    for name, then in (("weather-smhi-59.330-18.070.json", None), ("weather-smhi-1.000-2.000.json", old),
                       ("smhi-1.00-2.00.json", old), ("updates.json", old)):
        (tmp / name).write_text("[]")
        if then:
            os.utime(tmp / name, (then, then))
    weather.tidy(str(tmp))
    left = sorted(p.name for p in tmp.iterdir())
    check("forecasts a week old go, a newer one and other files stay", left == ["updates.json", "weather-smhi-59.330-18.070.json"], left)

    # the address book
    m = types.SimpleNamespace(contacts_dirty=True, contacts_path=str(tmp / "contacts.json"),
                              contacts={f"a{i}@example.org": {"name": "", "n": 1 + (i < 10) * 50} for i in range(mail.KEEP_ADDRESSES + 1)})
    mail.Mail.save_contacts(m)
    n = len(m.contacts)
    check("the address book keeps the most used, and the newest of the rest", n <= mail.KEEP_ADDRESSES and "a0@example.org" in m.contacts
          and f"a{mail.KEEP_ADDRESSES}@example.org" in m.contacts and "a10@example.org" not in m.contacts, n)
    m.contacts, m.contacts_dirty = {"b@example.org": {"name": "", "n": 1}}, True
    mail.Mail.save_contacts(m)
    check("a small one is left as it is", list(m.contacts) == ["b@example.org"], m.contacts)

    # its notifications
    class Conn:
        n = 0

        def send_and_get_reply(self, msg, timeout):
            self.n += 1
            return types.SimpleNamespace(body=(self.n,))
    try:
        from jeepney import DBusAddress
        import threading
        nt = types.SimpleNamespace(conn=Conn(), ids={}, lock=threading.Lock(), addr=DBusAddress("/x", "a.b", "a.b"),
                                   mail=types.SimpleNamespace(t=lambda k, **kw: k))
        for i in range(mail.KEEP_NOTIFIED + 5):
            mail.Notifier.post(nt, {"from": {"name": "A", "addr": "a@example.org"}, "subject": "s", "uid": str(i)})
        check("the newest notifications' buttons work, older ones are let go",
              list(nt.ids) == list(range(6, mail.KEEP_NOTIFIED + 6)), (len(nt.ids), list(nt.ids)[:2]))
    except ImportError:
        print("skip: no python-jeepney")

    # who sent which: a stand-in bus that says 100 calls and their answers, then stays
    fake = tmp / "bin"
    fake.mkdir()
    (fake / "busctl").write_text("#!/bin/sh\necho 'u 4194000'\n")
    (fake / "dbus-monitor").write_text(
        '#!/bin/sh\necho $$ > "$HOME/monitor"\n'
        'i=1; while [ $i -le 100 ]; do\n'
        'echo "method call time=1 sender=:1.$i -> destination=:1.1 serial=$i path=/x; interface=org.freedesktop.Notifications; member=Notify"\n'
        'echo "method return time=1 sender=:1.1 -> destination=:1.$i serial=9 reply_serial=$i"\necho "   uint32 $((i + 500))"\ni=$((i + 1)); done\n'
        'exec sleep 30\n')
    for f in fake.iterdir():
        f.chmod(0o755)
    p = subprocess.Popen(["awk", "-f", str(ROOT / "pills/notification/scripts/notif-watch.awk")], stdout=subprocess.PIPE, text=True,
                         env=dict(os.environ, PATH=f"{fake}:{os.environ['PATH']}", HOME=str(tmp)))
    said = [p.stdout.readline().split() for _ in range(100)]
    check("the watcher tells who sent each of 100 notifications", [s[0] for s in said] == [str(i + 500) for i in range(1, 101)]
          and all(s[1] == "4194000" for s in said), said[:2])
    monitor = int((tmp / "monitor").read_text())
    p.send_signal(signal.SIGKILL)
    p.wait()
    for _ in range(40):
        try:
            os.kill(monitor, 0)
        except ProcessLookupError:
            monitor = 0
            break
        time.sleep(0.05)
    check("the watcher killed: its dbus-monitor goes with it", monitor == 0)
    if monitor:
        os.kill(monitor, signal.SIGKILL)
print("all passed" if not bad else f"{bad} failed")
sys.exit(1 if bad else 0)
