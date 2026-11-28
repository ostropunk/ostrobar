#!/usr/bin/env python3
"""check-pill.py: how a pill does with the keyboard and a screen reader, on the running bar.

    python3 devtools/check-pill.py <pill>            e.g. weather, or the name of a pill of your own
    python3 devtools/check-pill.py <pill> --orca     … and what Orca really says (Orca installed)

It goes to the pill with the bar's keyboard navigation (as Super+B does, straight there), opens its card pinned
(Enter), goes through everything in it with Tab, comes back with Esc, and reports:

  - the pill on the bar: what a screen reader hears for it
  - its card: every place the keyboard stops (in reading order) and what's said there; any that
    say nothing, or only a sign ("+", "×"); ones that Tab never reaches; whether Esc leads back
  - with --orca: what Orca said (tests/orca_heard.py: Orca is restarted with its debug output
    read in memory; only what it says about the bar is kept)

It only reports (exit 0), nothing here is a rule; most of it comes for free when a card is built from
the bar's elements (docs/how-to/make-a-pill.md, "Keyboard and screen readers"). It takes the
keyboard for a few seconds: don't type meanwhile. Nothing in the card is used (no Enter or Space
inside it), so nothing changes.
"""
import json, os, re, subprocess, sys, time

BAR = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
args = [a for a in sys.argv[1:] if not a.startswith("--")]
if not args:
    sys.exit(__doc__)
PILL = args[0]
ORCA = "--orca" in sys.argv
WALK_ONLY = "--walk-only" in sys.argv          # (the walk alone: what --orca runs under Orca)


def ipc(*a):
    r = subprocess.run(["qs", "ipc", "-p", BAR, "call", *a], capture_output=True, text=True, timeout=20)
    return r.stdout.strip()


def key(k, wait=0.5):
    out = ipc("bar", "navKey", k)
    time.sleep(wait)
    return out


def says(out):
    m = re.search(r'says "(.*)"$', out)
    return m.group(1) if m else ""


def where(out):
    """Which stop it is: its place in the card's reading order (navKey's #n), and what it says."""
    m = re.search(r" #(\d+) says ", out)
    return (m.group(1) if m else "?") + "|" + says(out)


def level(out):
    return out.split(" ")[1] if " " in out else out


def walk():
    """Into the pill's card and through it; returns what was found."""
    found = {"bar": "", "stops": [], "audit": [], "esc_back": None, "in_bar": False, "card": None}
    if key("none") != "off":
        ipc("bar", "nav")
    if not ipc("bar", "navTo", PILL).startswith("on "):     # (straight there: nothing else said on the way)
        return found
    found["in_bar"] = True
    time.sleep(0.8)
    out = key("none")
    found["bar"] = says(out)
    out = key("enter", 1.6)              # opened pinned, the keyboard on its first stop
    if level(key("none")) == "bar":
        out = key("down", 1.2)           # (a card that was already open: into it)
    found["card"] = level(key("none")) != "bar"
    if found["card"]:
        audit = ipc("bar", "navAudit")
        found["audit"] = [l for l in audit.splitlines() if l.strip()]
        # Tab from where it lands (not always the first: the calendar starts on today) to the end, then
        # Shift+Tab from there back past the first, out to the bar: everything reached either way
        seen = []
        out = key("none")
        for _ in range(300):
            w = where(out)
            if level(out) == "bar" or w in seen:
                break
            seen.append(w)
            found["stops"].append(says(out))
            out = key("tab", 0.35)
        out = key("none")
        for _ in range(300):
            out = key("backtab", 0.35)
            w = where(out)
            if level(out) in ("bar", "off"):
                break
            if w not in seen:
                seen.append(w)
                found["stops"].append(says(out))
        # Esc: back in, then out with Esc (a card's own steps back first, a few at most)
        if level(key("none")) in ("bar",):
            key("enter", 1.6)
            if level(key("none")) == "bar":
                key("down", 1.2)
        for _ in range(4):
            out = key("esc", 0.6)
            if level(out) in ("bar", "off"):
                break
        found["esc_back"] = level(out) in ("bar", "off")
    if key("none") != "off":
        ipc("bar", "nav")
    return found


if WALK_ONLY:
    walk()
    sys.exit(0)

if not subprocess.run(["qs", "list", "--all"], capture_output=True, text=True).stdout.count(BAR):
    sys.exit(f"the bar isn't running (qs -p {BAR})")

heard = []
if ORCA:
    o = subprocess.run([sys.executable, "-I", os.path.join(BAR, "tests/orca_heard.py"), "--",
                        sys.executable, "-I", os.path.abspath(__file__), PILL, "--walk-only"],
                       capture_output=True, text=True, timeout=600)
    heard = [l for l in o.stdout.splitlines() if l.strip()]
f = walk()

print(f"── {PILL}")
if not f["in_bar"]:
    sys.exit(f"  not on the bar of the focused monitor (ipc call bar pills lists them)")
print(f"  on the bar: {f['bar']!r}" + ("" if f["bar"] else "   ← says nothing: give the pill an accessibleName"))
if f["card"] is False:
    print("  card: none (a button pill), or nothing to stop on in it: ↓ reads the card out instead"
          " (accessibleSummary). A view needs a size (width: root.peekWidth; height: root.peekHeight)"
          " for what's in it to count as on show")
else:
    notes = []
    audit = f["audit"]
    if audit and audit[0].startswith("(no stops"):
        print("  card: nothing to stop on; ↓ reads out: " + audit[0])
        print("    (buttons and rows in it with a PointingHandCursor are stops; a view without a size —"
              " width: root.peekWidth; height: root.peekHeight — shows none of them)")
    else:
        # what can be stopped on (a group, the calendar's days: once)
        stops, groups = [], set()
        for line in audit:
            g = re.search(r"\{group (\d+)\}$", line)
            if g:
                if g.group(1) in groups:
                    continue
                groups.add(g.group(1))
            stops.append(line)
        print(f"  card: {len(stops)} places to stop" + (f" ({len(groups)} a group: one stop, the arrows move in it)" if groups else ""))
        for line in stops:
            text = line.split("   [")[0]
            flag = ""
            if text == "(silent)":
                flag = "   ← says nothing: an accessibleName / Accessible.name"
            elif not re.search(r"\w", text.split(", ")[0]):     # (its name, before ", on" / ", off" …)
                flag = "   ← only a sign: say what it does (accessibleName, an IconButton's hint)"
            print(f"    {text}{flag}")
            if flag:
                notes.append(text)
        reached = len(f["stops"])
        reached = min(reached, len(stops))      # (a group's members count once, as in the list)
        print(f"  Tab: {reached} of {len(stops)} reached" + ("" if reached >= len(stops) else
              "   ← some only by the arrows or the mouse (in a scrolling list, the rows out of view count too)"))
        print("  Esc: " + ("back to the bar" if f["esc_back"] else "doesn't lead back to the bar   ← navBack() returning false at the end"))
        if notes:
            print(f"  {len(notes)} to look at (marked ←)")
        else:
            print("  every stop says something")
if ORCA:
    print("  Orca said:")
    for l in heard:
        print("    " + l)
