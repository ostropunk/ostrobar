#!/usr/bin/env python3
"""Weather for ostrobar from a forecast service that needs no account or key.

  weather.py --lat 59.33 --lon 18.07 [--provider smhi] [--model …] [--contact …]
      prints one JSON object (never crashes):
      {"ok": true, "provider": "SMHI", "now": {...}, "hours": [12 × {...}], "days": [7 × {...}],
       "sun": {"rise", "set"}, "stale": false}

Providers (--provider):
  smhi        SMHI, Sweden: the Nordics (snow1g)                          symbols: Wsymb2 as they are
  openmeteo   Open-Meteo: the whole world; --model picks a national model, e.g. icon_seamless (DWD),
              meteofrance_seamless, knmi_seamless, dmi_seamless, ukmo_seamless, metno_seamless
              (default: best_match)                                       WMO weather codes
  metno       MET Norway (yr.no): the whole world, best in the Nordics; they ask for an identifying
              User-Agent: --contact adds a website or address of yours to it (optional;
              "keyring": the one the setup kept in the keyring, service ostrobar-weather)
  brightsky   Bright Sky: DWD's (Germany's) open data; Germany, and Europe from DWD's stations
  fmi         FMI, Finland: Scandinavia, Finland and the Baltics

Whatever the provider, the bar gets the same thing: SMHI's field names and SMHI's weather symbols
(Wsymb2 1–27; each provider's codes are translated here), so the card's icons and the automations' weather
words work with any of them. Times are epoch ms. Cached 10 minutes per provider and place in
~/.cache/ostrobar/; when the service can't be reached the cached forecast is used ("stale": true).
"""
import argparse
import datetime as dt
import json
import math
import os
import pathlib
import re
import sys
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts"))
import paths  # noqa: E402  (the bar's folders: elements/scripts/paths.py)


def _identity():
    """elements/scripts/identity.py, loaded by its file (this runs with python -I: no import path)."""
    import importlib.util
    f = pathlib.Path(__file__).resolve().parents[3] / "elements" / "scripts" / "identity.py"
    spec = importlib.util.spec_from_file_location("identity", f)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod

MAX_AGE = 10 * 60
UA = _identity().user_agent("weather")
# how "bad" a symbol is, to pick one symbol for a whole day (thunder > snow > rain > cloud > sun)
SEVERITY = {1: 0, 2: 1, 3: 2, 4: 2, 5: 3, 6: 3, 7: 4, 8: 5, 18: 5, 9: 6, 19: 6, 10: 7, 20: 7,
            12: 6, 22: 6, 13: 7, 23: 7, 14: 8, 24: 8, 15: 6, 25: 6, 16: 7, 26: 7, 17: 8, 27: 8, 11: 9, 21: 9}
NAMES = {"smhi": "SMHI", "openmeteo": "Open-Meteo", "metno": "MET Norway", "brightsky": "DWD (Bright Sky)", "fmi": "FMI"}


def out(**o):
    print(json.dumps(o, ensure_ascii=False))
    sys.exit(0)


def ms(t):
    return int(t.timestamp() * 1000)


def utc(s):
    return dt.datetime.fromisoformat(s.replace("Z", "+00:00")).astimezone(dt.timezone.utc)


def sun_times(day, lat, lon):
    """Sunrise/sunset (UTC datetimes) for a date — NOAA's simplified algorithm, ±1–2 min."""
    n = day.timetuple().tm_yday
    g = 2 * math.pi / 365 * (n - 1)
    eqt = 229.18 * (0.000075 + 0.001868 * math.cos(g) - 0.032077 * math.sin(g)
                    - 0.014615 * math.cos(2 * g) - 0.040849 * math.sin(2 * g))
    decl = (0.006918 - 0.399912 * math.cos(g) + 0.070257 * math.sin(g) - 0.006758 * math.cos(2 * g)
            + 0.000907 * math.sin(2 * g) - 0.002697 * math.cos(3 * g) + 0.00148 * math.sin(3 * g))
    la = math.radians(lat)
    c = (math.cos(math.radians(90.833)) / (math.cos(la) * math.cos(decl))) - math.tan(la) * math.tan(decl)
    if c > 1 or c < -1:                       # polar night / midnight sun
        return None, None
    ha = math.degrees(math.acos(c))
    base = dt.datetime(day.year, day.month, day.day, tzinfo=dt.timezone.utc)
    rise = base + dt.timedelta(minutes=720 - 4 * (lon + ha) - eqt)
    sset = base + dt.timedelta(minutes=720 - 4 * (lon - ha) - eqt)
    return rise, sset


def is_night(t, lat, lon):
    rise, sset = sun_times(t.astimezone().date(), lat, lon)
    if rise is None:
        return t.month in (11, 12, 1, 2)
    return not (rise <= t <= sset)


def feels_like(temp, wind):
    """Wind chill (as SMHI/most services use it) when it's cold and windy, else the temperature."""
    v = wind * 3.6
    if temp > 10 or v < 4.8:
        return temp
    return 13.12 + 0.6215 * temp - 11.37 * v ** 0.16 + 0.3965 * temp * v ** 0.16


def num(v, default=0.0):
    try:
        f = float(v)
        return default if math.isnan(f) else f
    except (TypeError, ValueError):
        return default


def own_contact(contact):
    """The contact as given; "keyring": the one kept there (none when it's locked: never waits for it)."""
    if contact != "keyring":
        return contact
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "elements", "scripts"))
    import secretservice                                # noqa: E402
    return (secretservice.secret("ostrobar-weather", "contact", 3) or "").strip()[:200]


def get(url, contact=""):
    ua = f"{UA} {contact}".strip() if contact else UA
    req = urllib.request.Request(url, headers={"User-Agent": ua, "Accept-Encoding": "identity"})
    with urllib.request.urlopen(req, timeout=20) as r:
        return r.read().decode("utf-8")


# ─────────────── providers: each returns [(time, {SMHI field names…, "symbol_code": Wsymb2})] ───────────────

def smhi(lat, lon, a):
    url = ("https://opendata-download-metfcst.smhi.se/api/category/snow1g/version/1"
           f"/geotype/point/lon/{lon:.4f}/lat/{lat:.4f}/data.json")
    data = json.loads(get(url))
    return [(utc(s["time"]), s.get("data", {})) for s in data.get("timeSeries", [])]


# WMO weather codes (Open-Meteo) → Wsymb2
WMO = {0: 1, 1: 2, 2: 3, 3: 6, 45: 7, 48: 7, 51: 18, 53: 18, 55: 19, 56: 22, 57: 23,
       61: 18, 63: 19, 65: 20, 66: 22, 67: 23, 71: 25, 73: 26, 75: 27, 77: 25,
       80: 8, 81: 9, 82: 10, 85: 15, 86: 16, 95: 21, 96: 11, 99: 11}


def openmeteo(lat, lon, a):
    q = {"latitude": f"{lat:.4f}", "longitude": f"{lon:.4f}", "forecast_days": 8, "timezone": "UTC",
         "wind_speed_unit": "ms", "timeformat": "unixtime",
         "hourly": "temperature_2m,relative_humidity_2m,precipitation,precipitation_probability,weather_code,"
                   "pressure_msl,cloud_cover,visibility,wind_speed_10m,wind_direction_10m,wind_gusts_10m"}
    if a.model:
        q["models"] = a.model
    h = json.loads(get("https://api.open-meteo.com/v1/forecast?" + urllib.parse.urlencode(q)))["hourly"]
    rows = []
    for i, t in enumerate(h["time"]):
        v = lambda k: (h.get(k) or [None] * len(h["time"]))[i]
        if v("temperature_2m") is None:
            continue
        rows.append((dt.datetime.fromtimestamp(t, dt.timezone.utc), {
            "air_temperature": num(v("temperature_2m")), "wind_speed": num(v("wind_speed_10m")),
            "wind_speed_of_gust": num(v("wind_gusts_10m"), num(v("wind_speed_10m"))),
            "wind_from_direction": num(v("wind_direction_10m")), "precipitation_amount_mean": num(v("precipitation")),
            "probability_of_precipitation": num(v("precipitation_probability")), "relative_humidity": num(v("relative_humidity_2m")),
            "air_pressure_at_mean_sea_level": num(v("pressure_msl")), "cloud_area_fraction": num(v("cloud_cover")),
            "visibility_in_air": num(v("visibility")) / 1000, "symbol_code": WMO.get(int(num(v("weather_code"))), 0)}))
    return rows


# MET Norway symbol codes (without _day / _night / _polartwilight) → Wsymb2
METNO = {"clearsky": 1, "fair": 2, "partlycloudy": 3, "cloudy": 5, "fog": 7,
         "lightrainshowers": 8, "rainshowers": 9, "heavyrainshowers": 10,
         "lightsleetshowers": 12, "sleetshowers": 13, "heavysleetshowers": 14,
         "lightsnowshowers": 15, "snowshowers": 16, "heavysnowshowers": 17,
         "lightrain": 18, "rain": 19, "heavyrain": 20, "lightsleet": 22, "sleet": 23, "heavysleet": 24,
         "lightsnow": 25, "snow": 26, "heavysnow": 27}


def metno_symbol(code):
    code = re.sub(r"_(day|night|polartwilight)$", "", code or "")
    if "thunder" in code:
        return 11 if "showers" in code else 21
    return METNO.get(code, 0)


def metno(lat, lon, a):
    url = f"https://api.met.no/weatherapi/locationforecast/2.0/complete?lat={lat:.4f}&lon={lon:.4f}"
    rows = []
    for s in json.loads(get(url, own_contact(a.contact)))["properties"]["timeseries"]:
        d = s["data"]
        inst = d["instant"]["details"]
        nxt = d.get("next_1_hours") or d.get("next_6_hours") or d.get("next_12_hours") or {}
        det = nxt.get("details", {})
        rows.append((utc(s["time"]), {
            "air_temperature": num(inst.get("air_temperature")), "wind_speed": num(inst.get("wind_speed")),
            "wind_speed_of_gust": num(inst.get("wind_speed_of_gust"), num(inst.get("wind_speed"))),
            "wind_from_direction": num(inst.get("wind_from_direction")),
            # the amount for the interval up to the next step (1 h, later 6 h): the day sums stay right
            "precipitation_amount_mean": num(det.get("precipitation_amount")),
            "probability_of_precipitation": num(det.get("probability_of_precipitation")),
            "relative_humidity": num(inst.get("relative_humidity")),
            "air_pressure_at_mean_sea_level": num(inst.get("air_pressure_at_sea_level")),
            "cloud_area_fraction": num(inst.get("cloud_area_fraction")),
            "thunderstorm_probability": num(det.get("probability_of_thunder")),
            "symbol_code": metno_symbol(nxt.get("summary", {}).get("symbol_code"))}))
    return rows


def brightsky_symbol(condition, icon, precip, cloud):
    """Bright Sky's condition (what falls), else its icon (the sky), plus the amount → Wsymb2."""
    hard = 0 if precip < 0.5 else 1 if precip < 2 else 2
    if condition in ("rain", "sleet", "snow", "hail", "thunderstorm", "fog"):
        icon = condition
    if icon in ("clear-day", "clear-night"):
        return 1
    if icon in ("partly-cloudy-day", "partly-cloudy-night"):
        return 3
    if icon == "cloudy":
        return 6 if cloud >= 88 else 5
    if icon == "fog":
        return 7
    if icon == "rain":
        return 18 + hard
    if icon in ("sleet", "hail"):
        return 22 + hard
    if icon == "snow":
        return 25 + hard
    if icon == "thunderstorm":
        return 21
    return 2 if cloud < 30 else 3 if cloud < 70 else 5      # "wind" or nothing: by the cloud cover


def brightsky(lat, lon, a):
    start = dt.datetime.now(dt.timezone.utc).replace(minute=0, second=0, microsecond=0)
    q = {"lat": f"{lat:.4f}", "lon": f"{lon:.4f}", "date": start.isoformat(),
         "last_date": (start + dt.timedelta(days=8)).isoformat()}
    rows = []
    for w in json.loads(get("https://api.brightsky.dev/weather?" + urllib.parse.urlencode(q)))["weather"]:
        if w.get("temperature") is None:
            continue
        wind = num(w.get("wind_speed")) / 3.6                       # km/h → m/s
        p, cloud = num(w.get("precipitation")), num(w.get("cloud_cover"))
        rh = w.get("relative_humidity")
        if rh is None and w.get("dew_point") is not None:      # not measured there: from the dew point
            m = lambda c: math.exp(17.625 * c / (243.04 + c))
            rh = 100 * m(num(w["dew_point"])) / m(num(w["temperature"]))
        rows.append((utc(w["timestamp"]), {
            "air_temperature": num(w.get("temperature")), "wind_speed": wind,
            "wind_speed_of_gust": num(w.get("wind_gust_speed"), wind * 3.6) / 3.6,
            "wind_from_direction": num(w.get("wind_direction")), "precipitation_amount_mean": p,
            "probability_of_precipitation": num(w.get("precipitation_probability")),
            "relative_humidity": min(100.0, num(rh)), "air_pressure_at_mean_sea_level": num(w.get("pressure_msl")),
            "cloud_area_fraction": cloud, "visibility_in_air": num(w.get("visibility")) / 1000,
            "symbol_code": brightsky_symbol(w.get("condition"), w.get("icon"), p, cloud)}))
    return rows


# FMI WeatherSymbol3 → Wsymb2
FMI = {1: 1, 2: 3, 3: 6, 21: 8, 22: 9, 23: 10, 31: 18, 32: 19, 33: 20, 41: 15, 42: 16, 43: 17,
       51: 25, 52: 26, 53: 27, 61: 11, 62: 11, 63: 21, 64: 21, 71: 12, 72: 13, 73: 14,
       81: 22, 82: 23, 83: 24, 91: 7, 92: 7}


def fmi(lat, lon, a):
    start = dt.datetime.now(dt.timezone.utc).replace(minute=0, second=0, microsecond=0)
    q = {"service": "WFS", "version": "2.0.0", "request": "getFeature",
         "storedquery_id": "fmi::forecast::edited::weather::scandinavia::point::simple",
         "latlon": f"{lat:.4f},{lon:.4f}", "timestep": 60,
         "starttime": start.strftime("%Y-%m-%dT%H:%M:%SZ"), "endtime": (start + dt.timedelta(days=7)).strftime("%Y-%m-%dT%H:%M:%SZ"),
         "parameters": "Temperature,WindSpeedMS,WindDirection,WindGust,Humidity,Pressure,TotalCloudCover,Precipitation1h,PoP,WeatherSymbol3"}
    root = ET.fromstring(get("https://opendata.fmi.fi/wfs?" + urllib.parse.urlencode(q)))
    ns = {"BsWfs": "http://xml.fmi.fi/schema/wfs/2.0"}
    by_time = {}
    for el in root.iter("{http://xml.fmi.fi/schema/wfs/2.0}BsWfsElement"):
        t = el.find("BsWfs:Time", ns).text
        by_time.setdefault(t, {})[el.find("BsWfs:ParameterName", ns).text] = num(el.find("BsWfs:ParameterValue", ns).text, None)
    rows = []
    for t in sorted(by_time):
        v = by_time[t]
        if v.get("Temperature") is None:
            continue
        wind = num(v.get("WindSpeedMS"))
        rows.append((utc(t), {
            "air_temperature": v["Temperature"], "wind_speed": wind, "wind_speed_of_gust": num(v.get("WindGust"), wind),
            "wind_from_direction": num(v.get("WindDirection")), "precipitation_amount_mean": num(v.get("Precipitation1h")),
            "probability_of_precipitation": num(v.get("PoP")), "relative_humidity": num(v.get("Humidity")),
            "air_pressure_at_mean_sea_level": num(v.get("Pressure")), "cloud_area_fraction": num(v.get("TotalCloudCover")),
            "symbol_code": FMI.get(int(num(v.get("WeatherSymbol3"))), 0)}))
    return rows


PROVIDERS = {"smhi": smhi, "openmeteo": openmeteo, "metno": metno, "brightsky": brightsky, "fmi": fmi}


def fetch(provider, lat, lon, a):
    """The provider's steps, from the cache when it's fresh (or when the service can't be reached)."""
    cache_dir = str(paths.cache())
    os.makedirs(cache_dir, exist_ok=True)
    key = re.sub(r"[^a-z0-9_.-]", "", f"{provider}-{a.model or ''}").strip("-")
    path = os.path.join(cache_dir, f"weather-{key}-{lat:.3f}-{lon:.3f}.json")

    def load():
        with open(path) as f:
            return [(utc(t), d) for t, d in json.load(f)]
    if os.path.exists(path) and time.time() - os.path.getmtime(path) < MAX_AGE:
        return load(), False
    try:
        steps = PROVIDERS[provider](lat, lon, a)
        if not steps:
            raise ValueError("no forecast data")
        with open(path + ".tmp", "w") as f:
            json.dump([(t.isoformat(), d) for t, d in steps], f)
        os.replace(path + ".tmp", path)
        return steps, False
    except Exception:
        if os.path.exists(path):              # offline: the last known forecast
            return load(), True
        raise


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lat", type=float, required=True)
    ap.add_argument("--lon", type=float, required=True)
    ap.add_argument("--provider", default="smhi")
    ap.add_argument("--model", default="")
    ap.add_argument("--contact", default="")
    a = ap.parse_args()
    if a.provider not in PROVIDERS:
        out(ok=False, provider=a.provider, error=f"no provider \"{a.provider}\": " + ", ".join(sorted(PROVIDERS)))
    try:
        steps, stale = fetch(a.provider, a.lat, a.lon, a)
    except Exception as e:
        # outside: the place is outside the provider's area (SMHI: "FIELD POINT OUT OF BOUNDS")
        out(ok=False, provider=NAMES[a.provider], error=f"{type(e).__name__}: {e}"[:200],
            outside="OUT OF BOUNDS" in str(e).upper())

    now = dt.datetime.now(dt.timezone.utc)

    def entry(t, d):
        temp = num(d.get("air_temperature"))
        wind = num(d.get("wind_speed"))
        return {
            "t": ms(t), "temp": temp, "feels": round(feels_like(temp, wind), 1),
            "symbol": int(num(d.get("symbol_code"))), "night": is_night(t, a.lat, a.lon),
            "wind": wind, "gust": num(d.get("wind_speed_of_gust"), wind), "windDir": num(d.get("wind_from_direction")),
            "precip": num(d.get("precipitation_amount_mean")), "precipProb": num(d.get("probability_of_precipitation")),
            "humidity": num(d.get("relative_humidity")), "pressure": num(d.get("air_pressure_at_mean_sea_level")),
            "cloud": num(d.get("cloud_area_fraction")), "visibility": num(d.get("visibility_in_air")),
            "thunder": num(d.get("thunderstorm_probability")),
        }

    # "now" = the step closest to the current hour; then the next 12 hourly steps
    upcoming = [(t, d) for t, d in steps if t > now - dt.timedelta(minutes=30)] or steps[-1:]
    current = entry(*upcoming[0])
    hours = [entry(t, d) for t, d in upcoming[1:] if t - upcoming[0][0] <= dt.timedelta(hours=13)][:12]

    # days: min/max, precipitation sum, the day's most significant symbol (daytime preferred)
    by_day = {}
    for t, d in steps:
        if t.astimezone().date() >= now.astimezone().date():
            by_day.setdefault(t.astimezone().date(), []).append((t, d))
    days = []
    for day in sorted(by_day)[:7]:
        rows = by_day[day]
        temps = [num(d.get("air_temperature")) for _, d in rows]
        daytime = [(t, d) for t, d in rows if 9 <= t.astimezone().hour <= 18] or rows
        sym = max((int(num(d.get("symbol_code"))) for _, d in daytime), key=lambda s: SEVERITY.get(s, 0))
        # precipitation: each step is the total (mm) for its own interval, so just add them up
        precip = sum(num(d.get("precipitation_amount_mean")) for _, d in rows)
        days.append({"date": day.isoformat(), "min": min(temps), "max": max(temps), "symbol": sym,
                     "precip": round(precip, 1), "wind": max(num(d.get("wind_speed")) for _, d in rows)})

    rise, sset = sun_times(now.astimezone().date(), a.lat, a.lon)
    out(ok=True, provider=NAMES[a.provider] + (f" · {a.model}" if a.model else ""), stale=stale,
        now=current, hours=hours, days=days,
        sun={"rise": ms(rise) if rise else 0, "set": ms(sset) if sset else 0})


if __name__ == "__main__":
    main()
