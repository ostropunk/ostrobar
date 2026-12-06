#!/usr/bin/env python3
"""Sets up the weather pill: your place, and the forecast service. commands/install.py runs it
(WeatherConfig.json's "setup"); it runs by itself too:  python3 pills/weather/scripts/setup.py [--dry-run]

1. Your place: searched for by name (Open-Meteo's place search: free, no account; only the name you
   type is sent), chosen from the list. It's the bar's "location" in your config, which the theme
   rules use too (sunrise and sunset).
2. The service: the one made for that country is suggested (SMHI for Sweden, MET Norway, FMI,
   DWD), Open-Meteo anywhere else. MET Norway may get a contact of yours, if you like.
3. A forecast is fetched for that place with that service, and only then is anything written
   (after you've seen the change).
"""
import argparse
import json
import os
import subprocess
import sys
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(os.environ.get("OSTROBAR_DIR") or Path(__file__).resolve().parents[3]) / "elements" / "scripts"))
import configtext  # noqa: E402
import privateplace
import secretservice  # noqa: E402
from identity import user_agent  # noqa: E402
from lang import answer, ask, tr  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "weather.py"
GEOCODER = "https://geocoding-api.open-meteo.com/v1/search"
# the services (WeatherConfig.json), and the countries each is made for
SERVICES = [
    ("smhi", tr("SMHI (Sweden): the Nordics"), {"SE"}),
    ("metno", tr("MET Norway (yr.no): the whole world, best in the Nordics"), {"NO"}),
    ("fmi", tr("FMI (Finland): Scandinavia, Finland and the Baltics"), {"FI", "EE", "LV", "LT"}),
    ("brightsky", tr("DWD (Germany) through Bright Sky: Germany, Europe from DWD's stations"), {"DE"}),
    ("openmeteo", tr("Open-Meteo: the whole world"), set()),
]


def search(name, language):
    url = GEOCODER + "?" + urllib.parse.urlencode({"name": name, "count": 10, "language": language, "format": "json"})
    req = urllib.request.Request(url, headers={"User-Agent": user_agent("setup")})
    with urllib.request.urlopen(req, timeout=15) as r:
        return json.loads(r.read().decode("utf-8")).get("results") or []


def find_place(current, language):
    """{name, lat, lon, country} or None to keep what's there."""
    print("\n" + tr("Your place now: %1 (%2, %3)", current.get('name') or '?', current.get('lat'), current.get('lon')))
    while True:
        q = answer(tr("Your place: a name to search for (Enter = keep it)"))
        if not q:
            return None
        try:
            found = search(q, language)
        except OSError as e:
            print("  " + tr("The place search can't be reached (%1). Enter to keep your place, or try again.", e))
            continue
        if not found:
            print("  " + tr("Nothing by that name; another spelling, or a bigger place nearby?"))
            continue
        for i, p in enumerate(found, 1):
            where = ", ".join(x for x in (p.get("admin2"), p.get("admin1"), p.get("country")) if x)
            print(f"  {i:2}  {p['name']}" + (f", {where}" if where else ""))
        a = answer(tr("Which one (a number, Enter = search again)"))
        if a.isdigit() and 1 <= int(a) <= len(found):
            p = found[int(a) - 1]
            return {"name": p["name"], "lat": round(p["latitude"], 4), "lon": round(p["longitude"], 4),
                    "country": p.get("country_code", "")}


def forecast(provider, place, contact):
    cmd = ["python3", "-I", str(SCRIPT), "--lat", str(place["lat"]), "--lon", str(place["lon"]), "--provider", provider]
    if contact:
        cmd += ["--contact", contact]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {"ok": False, "error": (r.stderr or r.stdout).strip()[:200] or tr("no answer")}


def status():
    """Your place and service, when your config has them (not the defaults), or None."""
    try:
        own = configtext.loads(configtext.read())
    except ValueError:
        return None
    # (kept in the keyring: not looked up here, which could ask to unlock it unasked)
    place = tr("your place, in the keyring") if own.get("location") == privateplace.MARK else (own.get("location") or {}).get("name")
    mine = configtext.pill_settings(own, "weather") or {}
    if not place:
        return None
    return f"{place}" + (f", {mine['provider']}" if mine.get("provider") else "")


def main():
    ap = argparse.ArgumentParser(description="Set up the weather pill")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--status", action="store_true", help="say whether it's set up (exit 0) or not (1), change nothing")
    opts = ap.parse_args()
    if opts.status:
        line = status()
        print(line or tr("not set up yet"))
        return 0 if line else 1
    dry = opts.dry_run
    print(tr("Weather: your place, and the forecast service."))

    text = configtext.read()
    config = configtext.merged(text)
    current = configtext.pill_settings(config, "weather")
    if current is None:
        print(tr("The weather pill isn't on the bar or running as a background service, so there's nothing to set up (./install.sh puts it on)."))
        return 0
    defaults = check_defaults()
    here = {**defaults, **current}
    language = config.get("language") or "en"
    place_now = privateplace.load(config, "location") or {}

    place = find_place(place_now, language)
    country = (place or {}).get("country", "")

    print("\n" + tr("The forecast service:"))
    # a new place: the service made for its country, else Open-Meteo (it covers everywhere)
    suggested = next((key for key, _, lands in SERVICES if country in lands), "openmeteo") if place else None
    keep = here.get("provider", "smhi")
    for i, (key, label, _) in enumerate(SERVICES, 1):
        mark = "→" if key == keep else " "
        tip = ("   " + (tr("(made for that country)") if key != "openmeteo" else tr("(suggested: it covers everywhere)"))) if key == suggested else ""
        print(f"  {i} {mark} {label}{tip}")
    a = answer(tr("Which one (a number, Enter = the suggested one)") if suggested and suggested != keep
               else tr("Which one (a number, Enter = keep the marked one)"))
    provider = SERVICES[int(a) - 1][0] if a.isdigit() and 1 <= int(a) <= len(SERVICES) else (suggested or keep)

    contact = here.get("contact", "")
    if contact == "keyring":
        contact = secretservice.secret("ostrobar-weather", "contact") or ""
    if provider == "metno":
        print("\n" + tr("MET Norway asks apps to name a contact (sent only to them): a website or an address of yours."))
        contact = answer(tr("A contact (Enter = none, the bar's name only)"), contact)

    target = place or place_now
    print("\n" + tr("A forecast for %1 from %2 …", target.get('name'), provider))
    f = forecast(provider, target, contact)
    if not f.get("ok"):
        print("  " + tr("That didn't work: %1. Nothing written; try another service.", f.get('error', '?')))
        return 1
    now = f.get("now") or {}
    print("  " + tr("It works: %1 °C now, from %2.", now.get('temp', '?'), f.get('provider', provider)))

    new = text
    if place:
        loc = {"name": place["name"], "lat": place["lat"], "lon": place["lon"]}
        if loc != {k: place_now.get(k) for k in ("name", "lat", "lon")}:
            new = privateplace.save(new, "location", loc)     # into the keyring if there is one
    # the contact into the keyring when there is one (the config then says "keyring"), else as text
    if contact and not dry and secretservice.store("ostrobar-weather", "contact", "ostrobar: MET Norway contact", contact):
        contact = "keyring"
    elif not contact and not dry:
        secretservice.clear("ostrobar-weather", "contact")
    change = {"provider": None if provider == defaults.get("provider") else provider,
              "contact": contact or None}
    if any(current.get(k) != v for k, v in change.items()):
        new = configtext.set_pill(new, "weather", change)
    print()
    configtext.write(text, new, dry, lambda q: ask(q))
    return 0


def check_defaults():
    """The pill's settings as WeatherConfig.json has them."""
    import needs                                        # noqa: E402  (elements/scripts, on the path above)
    return needs.pill_config("weather").get("settings", {})


if __name__ == "__main__":
    try:
        sys.exit(main())
    except KeyboardInterrupt:
        print()
        sys.exit(130)
