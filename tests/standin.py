"""OSTROBAR-STANDIN: a pill's script with its network calls replaced, for the tests (tests must not call a
real service: their rates are limited, and a test round makes many calls). tests/lib.sh's `standin on`
copies the real script beside itself as .<name>-real.py and this file over it; `standin off` puts the real
one back. Run as the real script would be (same name and arguments: tests watch for its processes), it
loads the real one, replaces what would reach the network with made-up answers that each take
SLOW seconds (so a test can act while one is still coming), and runs its main().
  weather.py   every provider: a made-up forecast, the hours from now on
  atlas.py     the reverse lookup (Nominatim): a place named by its coordinates
"""
import datetime as dt
import importlib.util
import pathlib
import sys
import time

SLOW = 1.5
here = pathlib.Path(__file__).resolve()
spec = importlib.util.spec_from_file_location(f"real_{here.stem}", here.with_name(f".{here.stem}-real.py"))
real = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = real
spec.loader.exec_module(real)


def forecast(lat, lon, a):
    time.sleep(SLOW)
    hour = dt.datetime.now(dt.timezone.utc).replace(minute=0, second=0, microsecond=0)
    return [(hour + dt.timedelta(hours=h), {"air_temperature": 5.0 + h % 6, "wind_speed": 3.0,
             "wind_from_direction": 180, "relative_humidity": 80, "precipitation_amount_mean": 0.0,
             "symbol_code": 1 + h % 6}) for h in range(7 * 24)]


def reverse(lat, lon, lang=""):
    time.sleep(SLOW)
    return [{"lat": lat, "lon": lon, "name": f"Made-up place {lat:.3f}, {lon:.3f}", "detail": ""}]


if here.stem == "weather":
    for name in real.PROVIDERS:
        real.PROVIDERS[name] = forecast
elif here.stem == "atlas":
    real.places.nominatim_reverse = reverse
else:
    sys.exit(f"standin.py: no stand-in for {here.name}")
real.main()
