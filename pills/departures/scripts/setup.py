#!/usr/bin/env python3
"""Sets up the departures pill: where its data comes from and your stop. commands/install.py runs it (DeparturesConfig.json's "setup"); it runs by itself too:
python3 pills/departures/scripts/setup.py [--dry-run]

1. The provider: SL (Stockholm), Switzerland, … (scripts/providers/); one that's off says why.
2. Your home stop: searched for by name with that provider, chosen from the list (the pill's
   default is T-Centralen; the ⌂ in the card sets it too). The board starts there; a stop picked in
   the card holds until this setting changes.
Both go into your config as the pill's settings, after you've seen the change ("reminderCalendar",
from before a reminder's event was sent from the card, is taken out).
"""
import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or Path(__file__).resolve().parents[3]) / "elements" / "scripts"))
import configtext  # noqa: E402
from language import answer, ask, tr  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "departures.py"
# where each provider's data is for (its own info only has a name)
REGIONS = {"sl": tr("departures.stockholm_sl"), "swiss": tr("departures.switzerland"), "entur": tr("departures.norway"), "transitous": tr("departures.many_countries")}
MODES = {"METRO": tr("departures.metro"), "TRAIN": tr("departures.train"), "TRAM": tr("departures.tram"), "BUS": tr("departures.bus"), "SHIP": tr("departures.boat"), "FERRY": tr("departures.boat")}


def call(provider, *args):
    r = subprocess.run(["python3", "-I", str(SCRIPT), provider, *args], capture_output=True, text=True, timeout=30)
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {"ok": False, "error": (r.stderr or r.stdout).strip()[:200] or tr("departures.no_answer")}


def providers():
    """[(name, label, why it's off or "")] in the order departures.py lists them."""
    sys.path.insert(0, str(SCRIPT.parent))
    import departures                                   # noqa: E402  (only its PROVIDERS list)
    out = []
    for p in departures.PROVIDERS:
        info = call(p, "info")
        off = info.get("error", "") if info.get("needsContact") or not info.get("ok") else ""
        out.append((p, f"{REGIONS.get(p, p)}: {info.get('providerName') or p}", off))
    return out


def choose(items, current, what):
    """items: [(key, label, off)]; a number, Enter keeps current. Off ones can't be chosen."""
    for i, (key, label, off) in enumerate(items, 1):
        mark = "→" if key == current else " "
        print(f"  {i:2} {mark} {label}" + ("   " + tr("departures.off", off=off) if off else ""))
    while True:
        a = answer(what[1] if current else what[0])
        if not a and current:
            return current
        if a.isdigit() and 1 <= int(a) <= len(items):
            key, _, off = items[int(a) - 1]
            if off:
                print("  " + tr("departures.that_one_is_off", off=off))
                continue
            return key
        if not a:
            return None


def find_stop(provider, current):
    """Search by name until a stop is chosen: {provider, id, tripId, name}, or None to keep what's there."""
    if current:
        print("\n" + tr("departures.your_home_stop_now", get=current.get('name') or current.get('id')))
    while True:
        q = answer("\n" + (tr("departures.your_home_stop_a_name_to") if current
                           else tr("departures.your_home_stop_a_name_to_2")))
        if not q:
            return None
        r = call(provider, "search", "--query", q)
        if not r.get("ok"):
            print("  " + tr("departures.the_search_didn_t_work", error=r.get('error', '?')))
            continue
        stops = r.get("results", [])[:12]
        if not stops:
            print("  " + tr("departures.nothing_by_that_name_another_spelling"))
            continue
        for i, s in enumerate(stops, 1):
            modes = ", ".join(dict.fromkeys(MODES.get(m, m.lower()) for m in s.get("modes", [])))
            place = f", {s['locality']}" if s.get("locality") else ""
            print(f"  {i:2}  {s['name']}{place}" + (f"  ({modes})" if modes else ""))
        a = answer(tr("departures.which_one_a_number_enter_search"))
        if a.isdigit() and 1 <= int(a) <= len(stops):
            s = stops[int(a) - 1]
            return {"provider": provider, "id": str(s["id"]), "tripId": str(s.get("tripId") or s["id"]), "name": s["name"]}


def own_settings(pill):
    """The pill's settings in your own config file (not the defaults): None if it has none."""
    try:
        return configtext.pill_settings(configtext.loads(configtext.read()), pill) or None
    except ValueError:
        return None


def status():
    """Your provider and stop, when your config has them (not the defaults), or None."""
    mine = own_settings("departures") or {}
    stop = mine.get("stop")
    if not isinstance(stop, dict):
        return None
    return f"{stop.get('name') or stop.get('id')} ({stop.get('provider') or mine.get('provider', '')})"


def main():
    ap = argparse.ArgumentParser(description="Set up the departures pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("departures.not_set_up_yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("departures.departures_where_the_data_comes_from"))

    text = configtext.read()
    current = configtext.pill_settings(configtext.merged(text), "departures")
    if current is None:
        print(tr("departures.the_departures_pill_isn_t_on"))
        return 0
    here = {**pill_defaults(), **current}

    print("\n" + tr("departures.where_the_departures_come_from"))
    provider = choose(providers(), here.get("provider", "sl"),
                      (tr("departures.which_provider_a_number"), tr("departures.which_provider_a_number_enter_keep"))) \
        or here.get("provider", "sl")

    stop_now = here.get("stop") if isinstance(here.get("stop"), dict) and here["stop"].get("provider") == provider else None
    stop = find_stop(provider, stop_now) or stop_now

    # (a reminder's event goes wherever you send it from the card now: "reminderCalendar" is taken out)
    want = {"provider": provider, "stop": stop or None, "reminderCalendar": None}
    defaults_here = pill_defaults()
    # a value that's the pill's default needn't be in your config
    change = {k: (None if v == defaults_here.get(k) or v is None else v) for k, v in want.items()}
    if all((current.get(k) is None and v is None) or current.get(k) == v for k, v in change.items()):
        print("\n" + tr("departures.your_config_has_these_already"))
        return 0
    print()
    configtext.write(text, configtext.set_pill(text, "departures", change), dry, lambda q: ask(q))
    return 0


def pill_defaults():
    """The pill's settings as DeparturesConfig.json has them."""
    sys.path.insert(0, str(Path(configtext.__file__).parent))
    import needs                                        # noqa: E402
    return needs.pill_config("departures").get("settings", {})


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print()
        sys.exit(130)
