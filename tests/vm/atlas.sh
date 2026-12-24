# bash tests/vm/atlas.sh: the map: its tiles, the pointer and the keys on it, search, routes, what other pills send and ask, and
# where the computer is; last the one in the theme's colours. The services and geoclue are stand-ins: nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS $CLUE $SYSTEM 2>/dev/null; rm -rf "${T:?}"' EXIT
mkdir -p "$T/bin" "$T/cache" "$T/config/ostrobar/pills"; export XDG_CACHE_HOME=$T/cache HEARD=$T/heard; : >"$HEARD"; : >"$T/asked"; : >"$T/opened"
cp -r "$REPO"/tests/vm/{taker,giver} "$T/config/ostrobar/pills/"
printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$T" >"$T/bin/xdg-open"
# A stand-in for curl. Each request is written to $T/asked. A tile is a square with an edge, and its number decides its colour
cat >"$T/bin/curl" <<C
#!/usr/bin/env python3
import json, re, struct, sys, zlib
from pathlib import Path
from urllib.parse import unquote
T = Path("$T")
C
cat >>"$T/bin/curl" <<'C'
config = sys.stdin.read()
asked = re.findall(r'^(url|output) = "((?:\\.|[^"\\])*)"', config, re.M)
with (T / "asked").open("a") as to:
    to.writelines(unquote(value) + "\n" for key, value in asked if key == "url")
    to.writelines(line + "\n" for line in config.splitlines() if line.startswith("user-agent"))
part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
def tile(z, x, y):
    inner = bytes((225, 215 + 30 * (x % 2), 200 + 40 * (y % 2)))
    edge, line = b"\0" + b"\x70\x90\xc0" * 256, b"\0" + b"\x70\x90\xc0" + inner * 255
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", 256, 256, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(edge + line * 255)) + part(b"IEND", b"")
def lines(points):
    out, last = "", (0, 0)
    for at in points:
        now = [round(v * 1e6) for v in at]
        for value in (now[0] - last[0], now[1] - last[1]):
            value = ~(value << 1) if value < 0 else value << 1
            while value >= 32: out += chr((32 | value & 31) + 63); value >>= 5
            out += chr(value + 63)
        last = now
    return out
def varint(n):
    out = b""
    while n > 127: out += bytes((n & 127 | 128,)); n >>= 7
    return out + bytes((n,))
def field(number, value):
    if isinstance(value, int): return varint(number << 3) + varint(value)
    value = value.encode() if isinstance(value, str) else value
    return varint(number << 3 | 2) + varint(len(value)) + value
# A tile with map data: water to the left, a street with its name along it, and a town in the middle
def data(z, x, y):
    zig = lambda v: varint(v << 1 if v >= 0 else (-v << 1) - 1)
    def way(points, close=False):
        out, at = b"", (0, 0)
        for i, p in enumerate(points):
            if i < 2: out += varint((1 if i == 0 else 2) | (1 if i == 0 else len(points) - 1) << 3)
            out += zig(p[0] - at[0]) + zig(p[1] - at[1]); at = p
        return out + (varint(15) if close else b"")
    def sheet(name, kind, drawn, about):
        tags = b"".join(varint(i) * 2 for i in range(len(about)))
        feature = field(2, tags) + field(3, kind) + field(4, drawn)
        return field(3, field(1, name) + field(2, feature) + b"".join(field(3, k) for k in about) + b"".join(field(4, field(1, v)) for v in about.values()) + field(5, 4096))
    street = way([(0, 3000), (2000, 2600), (4096, 2900)])
    return (sheet("water", 3, way([(0, 0), (1300, 0), (1500, 4096), (0, 4096)], True), {"class": "lake"}) + sheet("transportation", 2, street, {"class": "primary"})
        + sheet("transportation_name", 2, street, {"class": "primary", "name": "Långa vägen"}) + sheet("place", 1, way([(2600, 1500)]), {"class": "town", "name": "Teststad %d" % (x % 10)}))
WAY = lines([(59.33, 18.07), (59.335, 18.08), (59.34, 18.075), (59.35, 18.1)])
for i, (key, url) in enumerate(asked):
    if key != "url": continue
    if found := re.search(r"/(\d+)/(\d+)/(\d+)\.png$", url):
        if (T / "away").exists(): sys.exit("curl: (6) Could not resolve host")
        Path(asked[i + 1][1]).write_bytes(tile(*map(int, found.groups())))
        print("\n200", end="")
        continue
    if found := re.search(r"/planet/made/(\d+)/(\d+)/(\d+)\.pbf$", url):
        if (T / "away").exists(): sys.exit("curl: (6) Could not resolve host")
        Path(asked[i + 1][1]).write_bytes(data(*map(int, found.groups())))
        print("\n200", end="")
        continue
    if url.endswith("openfreemap.org/planet"): answer = {"tiles": ["https://tiles.openfreemap.org/planet/made/{z}/{x}/{y}.pbf"]}
    elif "photon" in url:
        if (T / "away").exists(): sys.exit("curl: (6) Could not resolve host")
        one = lambda name, lat, lon: {"geometry": {"coordinates": [lon, lat]}, "properties": {"name": name, "city": "Madeupville", "country": "Land"}}
        answer = {"features": [] if "nowhere" in url else [one("Castle", 59.35, 18.1), one("Castle Inn", 59.36, 18.2)]}
    elif "nominatim" in url: answer = {"name": "A bench", "address": {"road": "Park Lane", "city": "Madeupville"}}
    elif "valhalla" in url: answer = {"trip": {"summary": {"length": 3.4, "time": 600}, "legs": [{"shape": WAY, "maneuvers": [{"instruction": "Turn left onto Park Lane", "length": 0.4}, {"instruction": "You have arrived", "length": 0}]}]}}
    else: answer = {"itineraries": [{"startTime": "2036-01-01T07:00:00Z", "endTime": "2036-01-01T07:20:00Z", "duration": 1200, "legs": [{"mode": "BUS", "routeShortName": "4", "from": {"name": "START"}, "to": {"name": "Castle stop"}, "legGeometry": {"points": WAY, "precision": 6}}]}]}
    print(json.dumps(answer) + "\n200", end="")
C
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH
# A stand-in for geoclue, on a system bus of its own. Without $T/clue, it refuses to say where the computer is
{ read -r DBUS_SYSTEM_BUS_ADDRESS; read -r SYSTEM; } < <(dbus-daemon --session --fork --print-address --print-pid); export DBUS_SYSTEM_BUS_ADDRESS
cat >"$T/clue.py" <<'P'
import os, sys, dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"]); name = dbus.service.BusName("org.freedesktop.GeoClue2", bus)
G, P = "org.freedesktop.GeoClue2", "org.freedesktop.DBus.Properties"
class Manager(dbus.service.Object):
    @dbus.service.method(G + ".Manager", out_signature="o")
    def GetClient(self): return "/c"
class Client(dbus.service.Object):
    @dbus.service.method(P, in_signature="ssv")
    def Set(self, interface, name, value): print(name, value, flush=True)
    @dbus.service.method(G + ".Client")
    def Start(self):
        if not os.path.exists(sys.argv[1]): raise dbus.DBusException("not allowed")
        GLib.timeout_add(300, lambda: self.LocationUpdated("/", "/l"))
    @dbus.service.method(G + ".Client")
    def Stop(self): print("stop", flush=True)
    @dbus.service.signal(G + ".Client", signature="oo")
    def LocationUpdated(self, old, new): pass
class Where(dbus.service.Object):
    @dbus.service.method(P, in_signature="ss", out_signature="v")
    def Get(self, interface, name): return {"Latitude": 59.31, "Longitude": 18.03}[name]
all = [Manager(bus, "/org/freedesktop/GeoClue2/Manager"), Client(bus, "/c"), Where(bus, "/l")]
GLib.MainLoop().run()
P
python3 "$T/clue.py" "$T/clue" >"$T/told" 2>&1 & CLUE=$!
# has COMMAND PATTERN WHAT: checks that COMMAND prints PATTERN within five seconds
has() { for _ in $(seq 50); do eval "$1" 2>/dev/null | grep -q -- "$2" && { echo "ok   $3"; return; }; sleep 0.1; done; echo "FAIL $3: $(eval "$1" 2>&1 | tail -3)"; BAD=$((BAD + 1)); }
place() { o atlas place; }
# count NAME X Y WIDTH HEIGHT: counts the pixels of a colour in a part of a picture
colours() { python3 - "$SHOTS/$1.png" "${@:2}" <<'P'
import sys, gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf
p = GdkPixbuf.Pixbuf.new_from_file(sys.argv[1]).new_subpixbuf(*map(int, sys.argv[2:6])); d, n, r = p.get_pixels(), p.get_n_channels(), p.get_rowstride()
light = sum(sum(d[y * r + x * n:y * r + x * n + 3]) > 550 for y in range(0, p.get_height(), 4) for x in range(0, p.get_width(), 4))
print("light" if light * 32 > p.get_width() * p.get_height() else "dark")
P
}
CARD=${CARD:-600 250 400 250}
mkconf() { config <<<"{ \"language\": \"en\", \"location\": { \"name\": \"Teststad\", \"lat\": 59.33, \"lon\": 18.07 }, \"bar\": { \"left\": [\"clock\"], \"center\": [{ \"atlas\": { \"themed\": ${THEMED:-false} } }], \"right\": [\"taker\", \"giver\"] }, \"extras\": { \"atlas.show\": true, \"atlas.route\": true, \"atlas.scheme\": true, \"taker.show\": true, \"taker.route\": true } }"; }
mkconf; begin; listen

echo "== the small one"
ok "nothing is asked before it's seen" "$(cat "$T/asked")" ""
point 640 16; has 'cat "$T/asked"' 'tile.openstreetmap.org/14/90' "its tiles come"; sleep 1; shot Virtual-1 atlas-peek
has 'cat "$T/asked"' "ostrobar-atlas" "who asks is said"; point 900 780; sleep 0.8

echo "== the map"
o atlas toggle; has on "Map, zoom 14" "the keyboard is on the map"; ok "and how to use it is said after the name" "$(more | cut -c1-18)" "Use the arrow keys"; sleep 1.2; shot Virtual-1 atlas-map; ok "dark, as the theme" "$(colours atlas-map $CARD)" dark
: >"$T/asked"; key 104; has 'cat "$T/asked"' "/15/" "Page Up: closer"; key $RIGHT $RIGHT $DOWN; ok "the arrows move it, not the keyboard" "$(on | grep -c "Map, zoom")" 1
point 800 400; timeout 5 ydotool mousemove -w -x 0 -y -2 >/dev/null; has 'cat "$T/asked"' "/1[4-9]/" "the wheel"; sleep 0.8
timeout 5 ydotool click 0x40 >/dev/null; for _ in 1 2 3 4 5 6; do timeout 5 ydotool mousemove -x -25 -y 8 >/dev/null; sleep 0.03; done; timeout 5 ydotool click 0x80 >/dev/null; sleep 0.8; ok "dragged, it stays open" "$(open)" '"open":"full"'; shot Virtual-1 atlas-dragged
point 800 400; timeout 5 ydotool click 0xC1 >/dev/null; has place "A bench" "the right button: what's there"; sleep 0.5; shot Virtual-1 atlas-there
n=$(wc -l <"$T/asked"); key $ESC; sleep 0.6; o atlas toggle; sleep 1.2; ok "as it was left, from what's kept" "$(grep -c png <(tail -n +$((n + 1)) "$T/asked"))" 0

echo "== search and routes"
timeout 5 wtype /; has on "Search for a place" "/ comes to the search"; announced >/dev/null; timeout 5 wtype "castle"; has 'cat "$T/asked"' "photon.*q=castle&limit=8&lat=" "asked when the typing rests"; sleep 0.6; shot Virtual-1 atlas-found; ok "what was found is said" "$(announced)" "2 places found. The first is Castle"
ok "once" "$(grep -c photon "$T/asked")" 1; key $ENTER; has place "^Castle" "Enter takes the first"; has on "Castle" "the keyboard is on it"; shot Virtual-1 atlas-place
reach "By bike" $TAB >/dev/null; key $SPACE; has 'cat "$T/asked"' '"costing":"bicycle"' "a way there"; sleep 1; ok "and it's said" "$(announced | tr ";" "\n" | tail -1)" "10 min, 3.4 km"; shot Virtual-1 atlas-route
reach "Public transport" $TAB >/dev/null; n=0; until [ "$(grep -c transitous "$T/asked")" -gt 0 ] || [ $((n += 1)) -gt 4 ]; do key $SPACE; reach "Public transport" $TAB >/dev/null; done; has 'cat "$T/asked"' "transitous.*toPlace=59.35,18.1" "by public transport"; sleep 1; shot Virtual-1 atlas-transit
reach "The show" $TAB >/dev/null; key $SPACE; has 'cat "$HEARD"' "taker.show from atlas: geo geo:59.35,18.1" "sent on"
reach "The route" $TAB >/dev/null; shot Virtual-1 atlas-send-route; key $SPACE; has 'cat "$HEARD"' '<type>transit</type>.*lat="59.35" lon="18.1"' "and the route"
key $ESC; point 640 16; sleep 1.2; shot Virtual-1 atlas-peek-route; timeout 5 wtype "nowh"; has on "Search for a place" "typed in the small one: on in the whole one"; timeout 5 wtype "ere"; has 'cat "$T/asked"' "q=nowhere" "all of it"; sleep 1.5; ok "that nothing was found is said" "$(announced | tr ";" "\n" | tail -1)" "Nothing found"; shot Virtual-1 atlas-nothing
touch "$T/away"; key 29+30; timeout 5 wtype "harbour"; sleep 1.5; ok "no answer: that's said, and what to do" "$(announced | tr ";" "\n" | tail -1)" "The service didn't answer. Check your internet connection, and try again."; shot Virtual-1 atlas-no-answer; rm "$T/away"
point 900 780; key $ESC $ESC

echo "== the rest of it"
o atlas toggle; sleep 0.8; timeout 5 wtype /; sleep 0.3; reach "Map layer: Terrain" $TAB >/dev/null; key $SPACE; has 'cat "$T/asked"' "opentopomap.org/1" "another layer"
ok "light" "$(o atlas scheme light)" light; sleep 1.5; shot Virtual-1 atlas-light; ok "it is" "$(colours atlas-light $CARD)" light; o atlas scheme "" >/dev/null
key 87; sleep 1.2; shot Virtual-1 atlas-whole; key 87; sleep 0.5
: >"$T/clue"; reach "Start over" $TAB >/dev/null; key $SPACE; has 'cat "$T/told"' "^stop" "geoclue is asked, and left"; sleep 0.6; ok "that it was found is said" "$(announced | tr ";" "\n" | tail -1)" "Your position was found"; shot Virtual-1 atlas-here; ok "by its name" "$(grep -c "DesktopId ostrobar" "$T/told")" 1; ok "no place" "$(place)" ""
rm "$T/clue"; key $SPACE; sleep 1.5; shot Virtual-1 atlas-nowhere; key $ESC

echo "== from others"
ok "a geo: address" "$(o atlas open "geo:59.4,18.2?q=The%20pier"; place)" "$(printf 'The pier\t59.4 18.2')"; has on "The pier" "its card is open"; key $ESC
ok "not one" "$(o atlas open "here" | grep -c "no geo")" 1
echo "== home"
end; grep -iE "panick|warn:|error:|refused" "$LOG" | grep -v "Gdk" | sort | uniq -c | head
config <<<'{ "language": "en", "location": "home", "home": { "name": "Made-up street 1", "lat": 59.4, "lon": 18.2 }, "bar": { "center": ["atlas"] }, "extras": { "atlas.show": true } }'; begin; listen
for said in "geo:59.4,18.2?q=Made-up%20street%201" "geo:59.4,18.2"; do o atlas open "$said" >/dev/null; has place "^Home" "by that word: $said"; sleep 1.2; ok "found there, it still is" "$(place)" "$(printf 'Home\t59.4 18.2')"; done
for _ in $(seq 30); do key $TAB; done; ok "no address, no coordinates" "$(grep -aE "Made-up|bench|59\.4" "$T/focus" | sort -u)" ""; ok "the keyboard's been there" "$(grep -ac "Home" "$T/focus" | sed 's/^[1-9].*/yes/')" yes; shot Virtual-1 atlas-home; key $ESC

echo "== in the theme's colours"
end; : >"$T/asked"; rm -rf "$T/cache/ostrobar"; THEMED=true mkconf; begin; o atlas toggle; has 'cat "$T/asked"' "openfreemap.org/planet$" "where the data is"; has 'cat "$T/asked"' "/planet/made/13/" "the data"
sleep 1.2; shot Virtual-1 atlas-themed; ok "dark, as the theme" "$(colours atlas-themed $CARD)" dark; ok "no tiles with it" "$(grep -c '\.png$' "$T/asked")" 0
key 104 104; sleep 1.5; shot Virtual-1 atlas-themed-near; ok "each of the data once" "$(grep pbf "$T/asked" | sort | uniq -d)" ""; ok "and where it is" "$(grep -c 'planet$' "$T/asked")" 1
: >"$T/asked"; key 104; sleep 1; ok "closer still: from what's here" "$(cat "$T/asked")" ""; o atlas scheme light >/dev/null; sleep 1; shot Virtual-1 atlas-themed-light; ok "light" "$(colours atlas-themed-light $CARD)" light; ok "from the same" "$(cat "$T/asked")" ""
ok "who made it" "$(reach OpenMapTiles $TAB)" "label: © OpenStreetMap contributors  ·  OpenFreeMap  ·  © OpenMapTiles"; key $ESC
ok "the keyboard goes to what's there" "$(grep -c "focus: no" "$LOG")" 0
grep -iE "panick|warn:|error:|refused" "$LOG" | grep -v "Gdk" | sort | uniq -c | head
echo "$BAD failed"
