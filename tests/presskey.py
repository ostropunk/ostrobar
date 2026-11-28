#!/usr/bin/env python3
"""Press a key on a temporary uinput keyboard, which the compositor treats like a real one.

    presskey.py <evdev code> [times]      e.g.  presskey.py 58 2   (Caps Lock, twice)

`wtype` can't test lock keys: it types through a virtual keyboard with its own lock state. This
can, but each new device starts with its locks off, and the keyboard LEDs (which the bar reads)
follow the last keyboard that changed: press an even number of times on the SAME device (one
call with times=2) to end where you started. Needs /dev/uinput writable for the user."""
import fcntl, os, struct, sys, time

UI_SET_EVBIT, UI_SET_KEYBIT, UI_DEV_SETUP, UI_DEV_CREATE, UI_DEV_DESTROY = 0x40045564, 0x40045565, 0x405c5503, 0x5501, 0x5502
EV_SYN, EV_KEY = 0, 1

def main():
    code = int(sys.argv[1]); times = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    emit = lambda t, c, v: os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
    try:
        fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY); fcntl.ioctl(fd, UI_SET_KEYBIT, code)
        fcntl.ioctl(fd, UI_DEV_SETUP, struct.pack("HHHH80sI", 0x03, 0x1234, 0x5679, 1, b"ostrobar-test-key", 0))
        fcntl.ioctl(fd, UI_DEV_CREATE); time.sleep(0.5)      # let the compositor pick it up
        for _ in range(times):
            emit(EV_KEY, code, 1); emit(EV_SYN, 0, 0); time.sleep(0.05)
            emit(EV_KEY, code, 0); emit(EV_SYN, 0, 0); time.sleep(0.4)
    finally:
        fcntl.ioctl(fd, UI_DEV_DESTROY); os.close(fd)

if __name__ == "__main__":
    main()
