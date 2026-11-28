#!/usr/bin/env python3
"""The ostrobar demo (~55 s): drives the bar with real clicks and key presses.
Run it through record.sh, which sets up a clean workspace and records it.

Clicks and special keys go through vinput.py (a virtual mouse + keyboard on /dev/uinput),
text through wtype (your real keyboard layout, so å ä ö work). The cursor is placed with
hyprctl.

Mail safety: the client only browses Sent (already read, so nothing gets marked read), and
the draft has no recipient and is cancelled with Esc. Ctrl+Enter (send) is never pressed.

The positions below are for a 2560x1440 monitor at 0,0 with the bar as it is now. When pills
move, update POS: take a screenshot of the bar (grim -g "0,0 2560x34" bar.png) and read off
the x of each pill's middle.
"""
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
QS = ["qs", "-p", os.path.expanduser("~/.config/quickshell/ostrobar"), "ipc", "call"]

Y = 17                      # the bar's middle
POS = {
    "music": 270,           # music pill (the title, not the music client's button on its left)
    "launcher": 1160,
    "date": 1230,
    "time": 1310,
    "mail": 1433,           # the mail pill in the messages box
    "bell": 1462,           # inside the bell with or without a count
    "departures": 2010,
    "weather": 2146,
}
REST = (1280, 900)          # somewhere empty, so cards close
# inside the mail client (1000 px panel centred under the bar)
MAIL_SENT = (830, 183)      # "Sent" in the folder list (4th folder)
MAIL_FIRST = (1100, 105)    # first message in the list
MAIL_SUBJECT = (1500, 133)  # compose: the subject field
MAIL_BODY = (1500, 175)     # compose: the body's first line


class VInput:
    def __init__(self):
        self.p = subprocess.Popen([sys.executable, "-I", os.path.join(HERE, "vinput.py")],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        if self.p.stdout.readline().strip() != "ready":
            sys.exit("vinput.py couldn't create the virtual device (is /dev/uinput writable?)")

    def __call__(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()
        self.p.stdout.readline()

    def close(self):
        self.p.stdin.close()
        self.p.wait()


def hy(e): subprocess.run(["hyprctl", "dispatch", e], capture_output=True)
def cur(x, y): hy(f"hl.dsp.cursor.move({{ x = {x}, y = {y} }})")
def qs(*a): subprocess.run(QS + list(a), capture_output=True)


pos = list(REST)


def glide(x, y, dur=0.25, steps=8):
    x0, y0 = pos
    for i in range(1, steps + 1):
        t = 1 - (1 - i / steps) ** 3
        cur(round(x0 + (x - x0) * t), round(y0 + (y - y0) * t))
        time.sleep(max(0, dur / steps - 0.012))     # a hyprctl call takes ~12 ms
    pos[:] = [x, y]


def at(x, y, hold=0.0): glide(x, y); time.sleep(hold)
def pill(name, hold=0.0): at(POS[name], Y, hold)
def rest(hold=0.5): at(*REST, hold)
def typ(text, gap=75): subprocess.run(["wtype", "-d", str(gap), text])   # gap in ms


def main():
    v = VInput()
    t0 = time.time()
    def mark(s): print(f"{time.time() - t0:5.1f}s {s}", file=sys.stderr)

    cur(*REST)
    time.sleep(1.0)
    # ── clock: calendar (click the date) — two months ahead, back to today
    mark("calendar")
    pill("date", 0.1); v("click"); time.sleep(1.6)
    v("key right"); time.sleep(0.6); v("key right"); time.sleep(0.6); v("key t"); time.sleep(0.9)
    rest(0.1); v("key esc"); time.sleep(0.6)
    # ── clock: timer / alarms (click the time)
    mark("timer")
    pill("time", 0.1); v("click"); time.sleep(1.4)
    v("key tab"); time.sleep(1.3); v("key tab"); time.sleep(0.5)
    rest(0.1); v("key esc"); time.sleep(0.6)
    # ── music: click → large view
    mark("music")
    pill("music", 0.05); v("click"); time.sleep(3.0)
    rest(0.1); v("key esc"); time.sleep(0.7)
    # ── SL and weather (hover)
    mark("departures")
    pill("departures", 1.8); rest(0.45)
    mark("weather")
    pill("weather", 2.0); rest(0.5)
    # ── launcher: maths, emoji, then open svt.se in Zen and close it again
    mark("launcher")
    pill("launcher", 0.1); v("click"); time.sleep(0.5)
    typ("12 * 7 + 1"); time.sleep(1.2)
    v("key ctrl+a"); typ(":heart"); time.sleep(1.3)      # ":" jumps to the emoji tab
    v("key shift+tab"); time.sleep(0.3)                  # back to Apps
    v("key ctrl+a"); typ("svt.se"); time.sleep(0.7)
    v("key enter")
    mark("zen")
    glide(1700, 700)
    for _ in range(40):                                  # wait for Zen's window
        clients = json.loads(subprocess.run(["hyprctl", "clients", "-j"], capture_output=True, text=True).stdout)
        if any(c["class"] == "zen" for c in clients):
            break
        time.sleep(0.1)
    time.sleep(3.6)
    hy('hl.dsp.window.close({ window = "class:^(zen)$" })'); time.sleep(1.0)
    rest(0.2)
    # ── notifications (hover the bell)
    mark("notifs")
    pill("bell", 2.0); rest(0.5)
    # ── mail: unread peek, Sent, read, full screen, a draft that's cancelled
    mark("mail")
    pill("mail", 1.7); v("click"); time.sleep(1.3)
    at(*MAIL_SENT, 0.1); v("click"); time.sleep(1.3)
    at(*MAIL_FIRST, 0.1); v("click"); time.sleep(2.2)
    at(1280, 700); v("key j"); time.sleep(1.3)
    v("key z"); time.sleep(1.5); v("key z"); time.sleep(0.8)
    v("key c"); time.sleep(0.6)                          # new mail; To stays empty: can't be sent
    at(*MAIL_SUBJECT, 0.05); v("click"); time.sleep(0.2)
    typ("Demo från ostrobar"); time.sleep(0.3)
    at(*MAIL_BODY, 0.05); v("click"); time.sleep(0.2)
    typ("Hej från ostrobar!"); time.sleep(0.8)
    v("key esc"); time.sleep(0.7)                        # cancel the draft
    qs("mail", "toggle"); time.sleep(0.5)                # close the client
    rest(1.2)
    mark("end")
    v.close()


if __name__ == "__main__":
    main()
