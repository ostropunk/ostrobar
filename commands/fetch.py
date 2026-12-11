#!/usr/bin/env python3
"""fastfetch with the ostrobar logo: the pill (docs/images/logo/), tilted, rolling about its long axis
in your theme's colours, until it settles with the name to the front.

    ostrobar fetch                       fastfetch, its logo the rolling pill
    ostrobar fetch --loop                the same, rolling on until you press a key
    ostrobar fetch --print               just the pill, still (for fastfetch's "logo": see below)
    ostrobar fetch --spin [--loop]       just the pill, rolling
    ostrobar fetch -- --structure Title:OS:Kernel    anything after -- goes to fastfetch

    --theme everforest/light    a theme other than the bar's     --width 60    the pill's width (columns)
    --style blocks|ascii        half blocks (sharp) or characters --turns 1    how far it rolls
    --seconds 2.4               how long it rolls (--loop: a half turn)
    --tilt 8 --yaw 22           the pose (degrees)

The pill is drawn in 24-bit colour (your terminal needs it: kitty, foot, alacritty, wezterm … do).
Plain fastfetch shows it still when "fastfetch" is in the theme's apps (themeApps). For a still logo
in a fastfetch config of your own:  ostrobar fetch --print > ~/.config/fastfetch/ostrobar.txt  and
in its config.jsonc (--print says the width and height, on stderr):
    "logo": {"type": "file-raw", "source": "~/.config/fastfetch/ostrobar.txt", "width": 60, "height": 12}

Only python3; the pill itself is elements/scripts/pillart.py.
"""
import argparse
import math
import os
import select
import shlex
import shutil
import signal
import subprocess
import sys
import termios
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(HERE / "elements" / "scripts"))
import configtext       # noqa: E402  JSON with // comments
from pillart import REST, Pill, lines     # noqa: E402  the pill itself

CONFIG = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "ostrobar" / "config.json"
FPS = 30


# --- the theme ------------------------------------------------------------------------------------

def theme_name():
    """the theme the bar shows now (⚙ and `ipc call theme set` switch it apart from config.json),
    asked of the running bar; else config.json's, else the default's"""
    if shutil.which("qs"):
        try:
            r = subprocess.run(["qs", "-p", str(HERE), "ipc", "call", "theme", "get"],
                               capture_output=True, text=True, timeout=2)
            name = r.stdout.strip()
            if r.returncode == 0 and "/" in name and " " not in name:
                return name
        except (OSError, subprocess.SubprocessError):
            pass
    for path in (CONFIG, HERE / "config.default.json"):
        try:
            name = configtext.loads(path.read_text()).get("theme")
        except (OSError, ValueError):
            continue
        if name:
            return name
    return "everforest/dark"


def load(name):
    # a theme of your own (~/.config/ostrobar/themes) before the bar's, as the bar has it (Catalog.themePath)
    own_path = CONFIG.parent / "themes" / f"{name}.json"
    path = own_path if own_path.is_file() else HERE / "themes" / f"{name}.json"
    own = configtext.loads(path.read_text())
    parent = load(own["inherits"]) if own.get("inherits") else {}
    out = dict(parent)
    for k, v in own.items():
        out[k] = {**parent[k], **v} if isinstance(v, dict) and isinstance(parent.get(k), dict) else v
    return out


def colour(theme, key, depth=0):
    v = theme.get("colors", {}).get(key)
    if v is None:
        return (128, 128, 128)
    if v in theme.get("palette", {}):
        v = theme["palette"][v]
    elif v != key and v in theme.get("colors", {}) and depth < 4:
        return colour(theme, v, depth + 1)
    h = v.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


# --- the pill -------------------------------------------------------------------------------------

def ease(t):
    """Quick at first, slow to a stop."""
    return 1 - (1 - t) ** 3


def draw(rows, up, column):
    """One frame where the pill is: `up` rows above the cursor, from `column`; the cursor stays."""
    buf = ["\x1b7", f"\x1b[{up}A" if up else ""]
    for row in rows:
        buf.append("\r" + (f"\x1b[{column}C" if column else "") + row + "\x1b[1B")
    buf.append("\x1b8")
    sys.stdout.write("".join(buf))
    sys.stdout.flush()


def animate(pill, args, up, column):
    """Roll the pill where it's already drawn, and let it settle."""
    frames = max(2, int(args.seconds * FPS))
    total = args.turns * 2 * math.pi
    sys.stdout.write("\x1b[?25l")
    try:
        for i in range(frames + 1):
            start = time.monotonic()
            draw(lines(pill.frame(total * (ease(i / frames) - 1) + REST), args.style), up, column)
            time.sleep(max(0, 1 / FPS - (time.monotonic() - start)))
    finally:
        sys.stdout.write("\x1b[?25h")
        sys.stdout.flush()


def roll_on(pill, args, up, column):
    """Roll the pill where it's already drawn until a key is pressed (or Ctrl+C), then on to the front
    and stop there. The words come round every half turn, so one half turn of frames, made as they're
    first needed, plays over and over: after the first round it costs next to nothing."""
    n = max(8, int(args.seconds * FPS))     # frames in a half turn
    cache = {}
    tty = sys.stdin.isatty()
    saved = termios.tcgetattr(sys.stdin) if tty else None
    if tty:     # keys without Enter, and not echoed over the pill
        raw = termios.tcgetattr(sys.stdin)
        raw[3] &= ~(termios.ICANON | termios.ECHO)
        raw[6][termios.VMIN], raw[6][termios.VTIME] = 0, 0
        termios.tcsetattr(sys.stdin, termios.TCSANOW, raw)
    sys.stdout.write("\x1b[?25l")
    i, stopping = 0, False
    try:
        while True:
            start = time.monotonic()
            k = i % n
            if k == 0 and stopping:
                break
            if k not in cache:
                cache[k] = lines(pill.frame(REST - math.pi + math.pi * k / n), args.style)
            draw(cache[k], up, column)
            if tty and select.select([sys.stdin], [], [], 0)[0]:
                os.read(sys.stdin.fileno(), 64)
                stopping = True
            i += 1
            time.sleep(max(0, 1 / FPS - (time.monotonic() - start)))
    finally:
        draw(lines(pill.frame(REST), args.style), up, column)
        if tty:
            termios.tcsetattr(sys.stdin, termios.TCSADRAIN, saved)
        sys.stdout.write("\x1b[?25h")
        sys.stdout.flush()


def fastfetch_args(pill, logo, rows, pad_top, pad_left, extra):
    return ["fastfetch", "--logo-type", "file-raw", "--logo", str(logo),
            "--logo-width", str(pill.w), "--logo-height", str(rows),
            "--logo-padding-top", str(pad_top), "--logo-padding-left", str(pad_left), *extra]


def fetch(pill, args, extra):
    """Roll the pill, then fastfetch over it: the still pill where it stopped, the facts beside it.
    fastfetch takes this process's place (exec), so it sees your shell as its parent, not python.
    --loop: fastfetch first (under your shell, for the same reason), then the pill rolls on above."""
    still = lines(pill.frame(REST), args.style)
    if not shutil.which("fastfetch"):
        print("ostrobar fetch: fastfetch isn't installed (sudo pacman -S fastfetch); the pill alone:", file=sys.stderr)
        print("\n".join(still))
        return
    logo = Path(os.environ.get("XDG_RUNTIME_DIR") or "/tmp") / f"ostrobar-fetch-{os.getuid()}.txt"
    logo.write_text("\n".join(still) + "\n")
    pad_top, pad_left = 1, 2
    cmd = fastfetch_args(pill, logo, len(still), pad_top, pad_left, extra)
    room = sys.stdout.isatty() and len(still) + pad_top < shutil.get_terminal_size().lines
    if args.loop:
        shell = os.environ.get("SHELL") or "/bin/sh"
        # "; true": the shell stays fastfetch's parent (a lone command it would exec)
        out = subprocess.run([shell, "-c", shlex.join(cmd + ["--pipe", "false"]) + "; true"],
                             stdout=subprocess.PIPE, text=True).stdout.rstrip("\n")
        sys.stdout.write(out + "\n")
        sys.stdout.flush()
        n = out.count("\n") + 1
        if room and n < shutil.get_terminal_size().lines:
            roll_on(pill, args, n - pad_top, pad_left)
        return
    if room and args.seconds > 0:
        sys.stdout.write("\n" * pad_top + "".join(" " * pad_left + row + "\n" for row in still))
        animate(pill, args, len(still), pad_left)
        sys.stdout.write(f"\x1b[{len(still) + pad_top}A\r")
        sys.stdout.flush()
    os.execvp("fastfetch", cmd)


def main():
    argv = sys.argv[1:]
    extra = argv[argv.index("--") + 1:] if "--" in argv else []
    argv = argv[:argv.index("--")] if "--" in argv else argv
    ap = argparse.ArgumentParser(prog="ostrobar fetch", description=__doc__.split("\n\nOnly python3")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--theme", default=None)
    ap.add_argument("--width", type=int, default=60)
    ap.add_argument("--style", choices=["blocks", "ascii"], default="blocks")
    ap.add_argument("--turns", type=float, default=1.0)
    ap.add_argument("--seconds", type=float, default=2.4)
    ap.add_argument("--tilt", type=float, default=8)
    ap.add_argument("--yaw", type=float, default=22)
    ap.add_argument("--loop", action="store_true")
    ap.add_argument("--print", action="store_true", dest="still")
    ap.add_argument("--spin", action="store_true")
    args = ap.parse_args(argv)
    try:
        theme = load(args.theme or theme_name())
    except (OSError, ValueError) as e:
        sys.exit(f"ostrobar fetch: no theme {args.theme or theme_name()!r} ({e})")
    pill = Pill(lambda k: colour(theme, k), max(16, args.width), args.tilt, args.yaw, args.style == "ascii")
    signal.signal(signal.SIGINT, lambda *_: sys.exit(130))     # (the finally blocks put the terminal back)
    if args.still:
        rows = lines(pill.frame(REST), args.style)
        print("\n".join(rows))
        print(f'"width": {pill.w}, "height": {len(rows)}', file=sys.stderr)
    elif args.spin:
        rows = lines(pill.frame(REST), args.style)
        print("\n".join(rows))
        (roll_on if args.loop else animate)(pill, args, len(rows), 0)
    else:
        fetch(pill, args, extra)


if __name__ == "__main__":
    main()
