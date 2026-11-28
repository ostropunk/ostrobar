# Virtual mouse + keyboard through /dev/uinput (no python-evdev needed).
# Reads commands on stdin, one per line:
#   click [left|right]        press+release a mouse button where the cursor is
#   key NAME[+NAME…]          e.g. "key esc", "key ctrl+w", "key shift+u"
#   type TEXT                 letters, digits and spaces (layout-independent ones)
# The cursor itself is placed with hyprctl (absolute), this only clicks/types.
import fcntl, os, struct, sys, time

UI_SET_EVBIT, UI_SET_KEYBIT, UI_SET_RELBIT = 0x40045564, 0x40045565, 0x40045566
UI_DEV_CREATE, UI_DEV_DESTROY = 0x5501, 0x5502
EV_SYN, EV_KEY, EV_REL = 0, 1, 2
BTN = {"left": 0x110, "right": 0x111}
KEYS = {"esc": 1, "tab": 15, "enter": 28, "ctrl": 29, "shift": 42, "alt": 56, "space": 57,
        "up": 103, "left": 105, "right": 106, "down": 108, "f11": 87, "backspace": 14}
for i, ch in enumerate("1234567890"): KEYS[ch] = 2 + i
for row, start in (("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)):
    for i, ch in enumerate(row): KEYS[ch] = start + i

fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
for ev in (EV_SYN, EV_KEY, EV_REL): fcntl.ioctl(fd, UI_SET_EVBIT, ev)
for code in list(range(1, 120)) + list(BTN.values()): fcntl.ioctl(fd, UI_SET_KEYBIT, code)
for rel in (0, 1): fcntl.ioctl(fd, UI_SET_RELBIT, rel)
os.write(fd, struct.pack("80sHHHHi", b"ostrobar-demo-input", 0x06, 0x1234, 0x5678, 1, 0) + b"\0" * (4 * 64 * 4))
fcntl.ioctl(fd, UI_DEV_CREATE)
time.sleep(0.6)   # let the compositor pick the device up

def emit(t, c, v):
    s = time.time()
    os.write(fd, struct.pack("llHHi", int(s), int((s % 1) * 1e6), t, c, v))
def syn(): emit(EV_SYN, 0, 0)
def press(code, down): emit(EV_KEY, code, 1 if down else 0); syn()

def combo(names):
    codes = [KEYS[n] for n in names]
    for c in codes: press(c, True); time.sleep(0.012)
    for c in reversed(codes): press(c, False); time.sleep(0.012)

print("ready", flush=True)
for line in sys.stdin:
    cmd, _, arg = line.rstrip("\n").partition(" ")
    if cmd == "click":
        b = BTN[arg or "left"]; press(b, True); time.sleep(0.04); press(b, False)
    elif cmd == "key":
        combo(arg.lower().split("+"))
    elif cmd == "type":
        for ch in arg:
            combo(["space"] if ch == " " else (["shift", ch.lower()] if ch.isupper() else [ch]))
            time.sleep(0.07)
    print("ok", flush=True)

fcntl.ioctl(fd, UI_DEV_DESTROY)
os.close(fd)
