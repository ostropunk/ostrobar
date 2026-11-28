#!/usr/bin/env python3
"""Move the real pointer with a temporary uinput mouse, so clients get genuine motion events
(Hyprland's cursor warp doesn't send motion within a surface).

    glide.py X Y [X Y ...]   glide to each point in turn, small steps, ~8 ms apart
    glide.py --click X Y     then a left click there (a real one, unlike anything wtype can do)
    glide.py --drag X Y X Y  press at the first point, glide on with the button held, release at the last
Positions are global layout pixels; progress is checked with `hyprctl cursorpos`.
"""
import fcntl, os, struct, subprocess, sys, time

UI_SET_EVBIT, UI_SET_RELBIT, UI_SET_KEYBIT = 0x40045564, 0x40045566, 0x40045565
UI_DEV_SETUP, UI_DEV_CREATE, UI_DEV_DESTROY = 0x405c5503, 0x5501, 0x5502
EV_SYN, EV_KEY, EV_REL = 0, 1, 2
REL_X, REL_Y, BTN_LEFT, SYN_REPORT = 0, 1, 0x110, 0

def emit(fd, t, c, v):
    os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))

def pos():
    out = subprocess.run(["hyprctl", "cursorpos"], capture_output=True, text=True).stdout
    x, y = out.strip().split(",")
    return int(x), int(y)

def main():
    args = sys.argv[1:]
    click = "--click" in args
    drag = "--drag" in args
    pts = [int(a) for a in args if a not in ("--click", "--drag")]
    targets = list(zip(pts[0::2], pts[1::2]))
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY); fcntl.ioctl(fd, UI_SET_KEYBIT, BTN_LEFT)
        fcntl.ioctl(fd, UI_SET_EVBIT, EV_REL)
        fcntl.ioctl(fd, UI_SET_RELBIT, REL_X); fcntl.ioctl(fd, UI_SET_RELBIT, REL_Y)
        name = b"claude-glide-mouse"
        setup = struct.pack("HHHH80sI", 0x03, 0x1234, 0x5678, 1, name, 0)   # BUS_USB
        fcntl.ioctl(fd, UI_DEV_SETUP, setup)
        fcntl.ioctl(fd, UI_DEV_CREATE)
        time.sleep(0.4)          # let the compositor pick the device up
        for n, (tx, ty) in enumerate(targets):
            if drag and n == 1:      # at the first point: press, then glide on holding it
                emit(fd, EV_KEY, BTN_LEFT, 1); emit(fd, EV_SYN, SYN_REPORT, 0); time.sleep(0.05)
            for _ in range(2000):
                x, y = pos()
                dx, dy = tx - x, ty - y
                if abs(dx) <= 1 and abs(dy) <= 1:
                    break
                sx = max(-2, min(2, dx)); sy = max(-2, min(2, dy))
                emit(fd, EV_REL, REL_X, sx); emit(fd, EV_REL, REL_Y, sy); emit(fd, EV_SYN, SYN_REPORT, 0)
                time.sleep(0.008)
        if drag:
            time.sleep(0.05); emit(fd, EV_KEY, BTN_LEFT, 0); emit(fd, EV_SYN, SYN_REPORT, 0); time.sleep(0.05)
        if click:
            for v in (1, 0):
                emit(fd, EV_KEY, BTN_LEFT, v); emit(fd, EV_SYN, SYN_REPORT, 0)
                time.sleep(0.05)
    finally:
        fcntl.ioctl(fd, UI_DEV_DESTROY)
        os.close(fd)

if __name__ == "__main__":
    main()
