# bash tests/vm/atlas.sh: the map: its tiles, the pointer and the keys on it, search, routes, what other pills send and ask, and
# where the computer is; last the one in the theme's colours. The services and geoclue are stand-ins: nothing here asks a real one.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; kill $FOCUS_RECORDER_PID $GEOCLUE_PID $SYSTEM_BUS_PID 2>/dev/null; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/bin" "$TEST_DIR/cache" "$TEST_DIR/config/ostrobar/pills"; export XDG_CACHE_HOME=$TEST_DIR/cache MESSAGE_LOG=$TEST_DIR/messages; : >"$MESSAGE_LOG"; : >"$TEST_DIR/requests"; : >"$TEST_DIR/opened"
cp -r "$REPO"/tests/vm/{taker,giver} "$TEST_DIR/config/ostrobar/pills/"
printf '#!/bin/sh\necho "$1" >>"%s/opened"\n' "$TEST_DIR" >"$TEST_DIR/bin/xdg-open"
# A stand-in for curl. Each request is written to $TEST_DIR/requests. A tile is a square with an edge, and its number decides its colour
cat >"$TEST_DIR/bin/curl" <<C
#!/usr/bin/env python3
import json, re, struct, sys, zlib
from pathlib import Path
from urllib.parse import unquote
TEST_DIR = Path("$TEST_DIR")
C
cat >>"$TEST_DIR/bin/curl" <<'C'
curl_config = sys.stdin.read()
options = re.findall(r'^(url|output) = "((?:\\.|[^"\\])*)"', curl_config, re.M)
with (TEST_DIR / "requests").open("a") as request_log:
    request_log.writelines(unquote(value) + "\n" for key, value in options if key == "url")
    request_log.writelines(line + "\n" for line in curl_config.splitlines() if line.startswith("user-agent"))
png_chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
def png_tile(z, x, y):
    inner_color = bytes((225, 215 + 30 * (x % 2), 200 + 40 * (y % 2)))
    edge_row, inner_row = b"\0" + b"\x70\x90\xc0" * 256, b"\0" + b"\x70\x90\xc0" + inner_color * 255
    return b"\x89PNG\r\n\x1a\n" + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 256, 256, 8, 2, 0, 0, 0)) + png_chunk(b"IDAT", zlib.compress(edge_row + inner_row * 255)) + png_chunk(b"IEND", b"")
def encode_polyline(points):
    encoded, previous = "", (0, 0)
    for point in points:
        scaled = [round(degrees * 1e6) for degrees in point]
        for value in (scaled[0] - previous[0], scaled[1] - previous[1]):
            value = ~(value << 1) if value < 0 else value << 1
            while value >= 32: encoded += chr((32 | value & 31) + 63); value >>= 5
            encoded += chr(value + 63)
        previous = scaled
    return encoded
def encode_varint(number):
    encoded = b""
    while number > 127: encoded += bytes((number & 127 | 128,)); number >>= 7
    return encoded + bytes((number,))
def encode_field(number, value):
    if isinstance(value, int): return encode_varint(number << 3) + encode_varint(value)
    value = value.encode() if isinstance(value, str) else value
    return encode_varint(number << 3 | 2) + encode_varint(len(value)) + value
# A tile with map data: water to the left, a street with its name along it, and a town in the middle
def vector_tile(z, x, y):
    encode_zigzag = lambda number: encode_varint(number << 1 if number >= 0 else (-number << 1) - 1)
    def encode_path(points, close=False):
        encoded, previous = b"", (0, 0)
        for i, point in enumerate(points):
            if i < 2: encoded += encode_varint((1 if i == 0 else 2) | (1 if i == 0 else len(points) - 1) << 3)
            encoded += encode_zigzag(point[0] - previous[0]) + encode_zigzag(point[1] - previous[1]); previous = point
        return encoded + (encode_varint(15) if close else b"")
    def encode_layer(name, kind, geometry, attributes):
        tags = b"".join(encode_varint(i) * 2 for i in range(len(attributes)))
        feature = encode_field(2, tags) + encode_field(3, kind) + encode_field(4, geometry)
        return encode_field(3, encode_field(1, name) + encode_field(2, feature) + b"".join(encode_field(3, key) for key in attributes) + b"".join(encode_field(4, encode_field(1, value)) for value in attributes.values()) + encode_field(5, 4096))
    street = encode_path([(0, 3000), (2000, 2600), (4096, 2900)])
    return (encode_layer("water", 3, encode_path([(0, 0), (1300, 0), (1500, 4096), (0, 4096)], True), {"class": "lake"}) + encode_layer("transportation", 2, street, {"class": "primary"})
        + encode_layer("transportation_name", 2, street, {"class": "primary", "name": "Långa vägen"}) + encode_layer("place", 1, encode_path([(2600, 1500)]), {"class": "town", "name": "Teststad %d" % (x % 10)}))
ROUTE_SHAPE = encode_polyline([(59.33, 18.07), (59.335, 18.08), (59.34, 18.075), (59.35, 18.1)])
for i, (key, url) in enumerate(options):
    if key != "url": continue
    if match := re.search(r"/(\d+)/(\d+)/(\d+)\.png$", url):
        if (TEST_DIR / "offline").exists(): sys.exit("curl: (6) Could not resolve host")
        Path(options[i + 1][1]).write_bytes(png_tile(*map(int, match.groups())))
        print("\n200", end="")
        continue
    if match := re.search(r"/planet/made/(\d+)/(\d+)/(\d+)\.pbf$", url):
        if (TEST_DIR / "offline").exists(): sys.exit("curl: (6) Could not resolve host")
        Path(options[i + 1][1]).write_bytes(vector_tile(*map(int, match.groups())))
        print("\n200", end="")
        continue
    if url.endswith("openfreemap.org/planet"): answer = {"tiles": ["https://tiles.openfreemap.org/planet/made/{z}/{x}/{y}.pbf"]}
    elif "photon" in url:
        if (TEST_DIR / "offline").exists(): sys.exit("curl: (6) Could not resolve host")
        feature = lambda name, lat, lon: {"geometry": {"coordinates": [lon, lat]}, "properties": {"name": name, "city": "Madeupville", "country": "Land"}}
        answer = {"features": [] if "nowhere" in url else [feature("Castle", 59.35, 18.1), feature("Castle Inn", 59.36, 18.2)]}
    elif "nominatim" in url: answer = {"name": "A bench", "address": {"road": "Park Lane", "city": "Madeupville"}}
    elif "valhalla" in url: answer = {"trip": {"summary": {"length": 3.4, "time": 600}, "legs": [{"shape": ROUTE_SHAPE, "maneuvers": [{"instruction": "Turn left onto Park Lane", "length": 0.4}, {"instruction": "You have arrived", "length": 0}]}]}}
    else: answer = {"itineraries": [{"startTime": "2036-01-01T07:00:00Z", "endTime": "2036-01-01T07:20:00Z", "duration": 1200, "legs": [{"mode": "BUS", "routeShortName": "4", "from": {"name": "START"}, "to": {"name": "Castle stop"}, "legGeometry": {"points": ROUTE_SHAPE, "precision": 6}}]}]}
    print(json.dumps(answer) + "\n200", end="")
C
chmod +x "$TEST_DIR"/bin/*; export PATH=$TEST_DIR/bin:$PATH
# A stand-in for geoclue, on a system bus of its own. Without $TEST_DIR/location-allowed, it refuses to say where the computer is
{ read -r DBUS_SYSTEM_BUS_ADDRESS; read -r SYSTEM_BUS_PID; } < <(dbus-daemon --session --fork --print-address --print-pid); export DBUS_SYSTEM_BUS_ADDRESS
cat >"$TEST_DIR/clue.py" <<'P'
import os, sys, dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"]); bus_name = dbus.service.BusName("org.freedesktop.GeoClue2", bus)
GEOCLUE, PROPERTIES = "org.freedesktop.GeoClue2", "org.freedesktop.DBus.Properties"
class Manager(dbus.service.Object):
    @dbus.service.method(GEOCLUE + ".Manager", out_signature="o")
    def GetClient(self): return "/c"
class Client(dbus.service.Object):
    @dbus.service.method(PROPERTIES, in_signature="ssv")
    def Set(self, interface, name, value): print(name, value, flush=True)
    @dbus.service.method(GEOCLUE + ".Client")
    def Start(self):
        if not os.path.exists(sys.argv[1]): raise dbus.DBusException("not allowed")
        GLib.timeout_add(300, lambda: self.LocationUpdated("/", "/l"))
    @dbus.service.method(GEOCLUE + ".Client")
    def Stop(self): print("stop", flush=True)
    @dbus.service.signal(GEOCLUE + ".Client", signature="oo")
    def LocationUpdated(self, old, new): pass
class Location(dbus.service.Object):
    @dbus.service.method(PROPERTIES, in_signature="ss", out_signature="v")
    def Get(self, interface, name): return {"Latitude": 59.31, "Longitude": 18.03}[name]
services = [Manager(bus, "/org/freedesktop/GeoClue2/Manager"), Client(bus, "/c"), Location(bus, "/l")]
GLib.MainLoop().run()
P
python3 "$TEST_DIR/clue.py" "$TEST_DIR/location-allowed" >"$TEST_DIR/geoclue-calls" 2>&1 & GEOCLUE_PID=$!
# expect_output_soon WHAT: COMMAND PATTERN checks that COMMAND prints PATTERN within five seconds
chosen_place() { ostrobar atlas chosenPlace; }
# picture_brightness NAME X Y WIDTH HEIGHT: whether that part of a picture is light or dark
picture_brightness() { python3 - "$SCREENSHOT_DIR/$1.png" "${@:2}" <<'P'
import sys, gi
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf
pixbuf = GdkPixbuf.Pixbuf.new_from_file(sys.argv[1]).new_subpixbuf(*map(int, sys.argv[2:6])); pixels, channels, row_stride = pixbuf.get_pixels(), pixbuf.get_n_channels(), pixbuf.get_rowstride()
light_count = sum(sum(pixels[y * row_stride + x * channels:y * row_stride + x * channels + 3]) > 550 for y in range(0, pixbuf.get_height(), 4) for x in range(0, pixbuf.get_width(), 4))
print("light" if light_count * 32 > pixbuf.get_width() * pixbuf.get_height() else "dark")
P
}
MAP_AREA=${MAP_AREA:-600 250 400 250}
configure_atlas() { write_config <<<"{ \"language\": \"en\", \"location\": { \"name\": \"Teststad\", \"lat\": 59.33, \"lon\": 18.07 }, \"bar\": { \"left\": [\"clock\"], \"center\": [{ \"atlas\": { \"themed\": ${THEMED:-false} } }], \"right\": [\"taker\", \"giver\"] }, \"extras\": { \"atlas.show\": true, \"atlas.route\": true, \"atlas.scheme\": true, \"taker.show\": true, \"taker.route\": true } }"; }
configure_atlas; start_bar; record_focus

echo "== the small one"
expect "nothing is asked before it's seen" "$(cat "$TEST_DIR/requests")" ""
move_cursor 640 16; expect_output_soon "its tiles come" 'cat "$TEST_DIR/requests"' 'tile.openstreetmap.org/14/90.*\.png$'; sleep 1; screenshot Virtual-1 atlas-peek
expect_output_soon "who asks is said" 'cat "$TEST_DIR/requests"' "ostrobar-atlas"; move_cursor 900 780; sleep 0.8

echo "== the map"
ostrobar atlas toggle; expect_output_soon "the keyboard is on the map" focused "Map, zoom 14"; expect "and how to use it is said after the name" "$(focused_description | cut -c1-18)" "Use the arrow keys"; sleep 1.2; screenshot Virtual-1 atlas-map; expect "dark, as the theme" "$(picture_brightness atlas-map $MAP_AREA)" dark
: >"$TEST_DIR/requests"; press_key 104; expect_output_soon "Page Up: closer" 'cat "$TEST_DIR/requests"' "/15/"; press_key $RIGHT $RIGHT $DOWN; expect "the arrows move it, not the keyboard" "$(focused | grep -c "Map, zoom")" 1
zoom_level() { focused | grep -oE 'zoom [0-9]+'; }; zoom_before=$(zoom_level)
move_cursor 800 400; timeout 5 ydotool mousemove -w -x 0 -y -2 >/dev/null; expect "the wheel changes the zoom, one level for two steps" "$zoom_before, $(wait_until zoom_level "zoom 14" 30)" "zoom 15, zoom 14"; sleep 0.8
timeout 5 ydotool click 0x40 >/dev/null; for _ in 1 2 3 4 5 6; do timeout 5 ydotool mousemove -x -25 -y 8 >/dev/null; sleep 0.03; done; timeout 5 ydotool click 0x80 >/dev/null; sleep 0.8; expect "dragged, it stays open" "$(card_state)" '"open":"full"'; screenshot Virtual-1 atlas-dragged
move_cursor 800 400; timeout 5 ydotool click 0xC1 >/dev/null; expect_output_soon "the right button: what's there" chosen_place "A bench"; sleep 0.5; screenshot Virtual-1 atlas-there
requests_before=$(wc -l <"$TEST_DIR/requests"); press_key $ESC; sleep 0.6; ostrobar atlas toggle; sleep 1.2; expect "as it was left, from what's kept" "$(grep -c '\.png$' <(tail -n +$((requests_before + 1)) "$TEST_DIR/requests"))" 0

echo "== search and routes"
timeout 5 wtype /; expect_output_soon "/ comes to the search" focused "Search for a place"; take_announcements >/dev/null; timeout 5 wtype "castle"; expect_output_soon "asked when the typing rests" 'cat "$TEST_DIR/requests"' "photon.*q=castle&limit=8&lat="; sleep 0.6; screenshot Virtual-1 atlas-found; expect "what was found is said" "$(take_announcements)" "2 places found. The first is Castle"
expect "the place search is asked only once for what was typed" "$(grep -c photon "$TEST_DIR/requests")" 1; press_key $ENTER; expect_output_soon "Enter takes the first" chosen_place "^Castle"; expect_output_soon "the keyboard is on it" focused "Castle"; screenshot Virtual-1 atlas-place
move_focus_to "By bike" $TAB >/dev/null; press_key $SPACE; expect_output_soon "a way there" 'cat "$TEST_DIR/requests"' '"costing":"bicycle"'; sleep 1; expect "and it's said" "$(take_announcements | tr ";" "\n" | tail -1)" "10 min, 3.4 km"; screenshot Virtual-1 atlas-route
move_focus_to "Public transport" $TAB >/dev/null; attempts=0; until [ "$(grep -c transitous "$TEST_DIR/requests")" -gt 0 ] || [ $((attempts += 1)) -gt 4 ]; do press_key $SPACE; move_focus_to "Public transport" $TAB >/dev/null; done; expect_output_soon "by public transport" 'cat "$TEST_DIR/requests"' "transitous.*toPlace=59.35,18.1"; sleep 1; screenshot Virtual-1 atlas-transit
move_focus_to "The show" $TAB >/dev/null; press_key $SPACE; expect_output_soon "the place is sent to the chosen pill" 'cat "$MESSAGE_LOG"' "taker.show from atlas: geo geo:59.35,18.1"
move_focus_to "The route" $TAB >/dev/null; screenshot Virtual-1 atlas-send-route; press_key $SPACE; expect_output_soon "and the route" 'cat "$MESSAGE_LOG"' '<type>transit</type>.*lat="59.35" lon="18.1"'
press_key $ESC; move_cursor 640 16; sleep 1.2; screenshot Virtual-1 atlas-peek-route; timeout 5 wtype "nowh"; expect_output_soon "typed in the small one: on in the whole one" focused "Search for a place"; timeout 5 wtype "ere"; expect_output_soon "the search in the large map has the letters typed in both cards" 'cat "$TEST_DIR/requests"' "q=nowhere"; expect_output_soon "that nothing was found is said" take_announcements "Nothing found"; screenshot Virtual-1 atlas-nothing
timeout 5 wtype "x"; expect_output_soon "and once more when the next search finds nothing either" take_announcements "Nothing found"
touch "$TEST_DIR/offline"; press_key 29+30; timeout 5 wtype "harbour"; expect_output_soon "no answer: that's said, and what to do" take_announcements "The service didn't answer. Check your internet connection, and try again."; screenshot Virtual-1 atlas-no-answer; rm "$TEST_DIR/offline"
move_cursor 900 780; press_key $ESC $ESC

echo "== the rest of it"
ostrobar atlas toggle; sleep 0.8; timeout 5 wtype /; sleep 0.3; move_focus_to "Map layer: Terrain" $TAB >/dev/null; press_key $SPACE; expect_output_soon "choosing Terrain fetches tiles from OpenTopoMap" 'cat "$TEST_DIR/requests"' "opentopomap.org/1"
expect "'atlas scheme light' answers light" "$(ostrobar atlas scheme light)" light; sleep 1.5; screenshot Virtual-1 atlas-light; expect "the map is drawn light after 'atlas scheme light'" "$(picture_brightness atlas-light $MAP_AREA)" light; ostrobar atlas scheme "" >/dev/null
press_key 87; sleep 1.2; screenshot Virtual-1 atlas-whole; press_key 87; sleep 0.5
: >"$TEST_DIR/location-allowed"; move_focus_to "Start over" $TAB >/dev/null; press_key $SPACE; expect_output_soon "geoclue is asked, and left" 'cat "$TEST_DIR/geoclue-calls"' "^stop"; sleep 0.6; expect "that it was found is said" "$(take_announcements | tr ";" "\n" | tail -1)" "Your position was found"; screenshot Virtual-1 atlas-here; expect "by its name" "$(grep -c "DesktopId ostrobar" "$TEST_DIR/geoclue-calls")" 1; expect "Start over clears the chosen place" "$(chosen_place)" ""
rm "$TEST_DIR/location-allowed"; press_key $SPACE; sleep 1.5; screenshot Virtual-1 atlas-nowhere; press_key $ESC

echo "== from others"
expect "a geo: address" "$(ostrobar atlas open "geo:59.4,18.2?q=The%20pier"; chosen_place)" "$(printf 'The pier\t59.4 18.2')"; expect_output_soon "its card is open" focused "The pier"; press_key $ESC
expect "'atlas open' refuses an address that isn't geo:" "$(ostrobar atlas open "here" | grep -c "no geo")" 1
echo "== home"
stop_bar
write_config <<<'{ "language": "en", "location": "home", "home": { "name": "Made-up street 1", "lat": 59.4, "lon": 18.2 }, "bar": { "center": ["atlas"] }, "extras": { "atlas.show": true } }'; start_bar; record_focus
for address in "geo:59.4,18.2?q=Made-up%20street%201" "geo:59.4,18.2"; do ostrobar atlas open "$address" >/dev/null; expect_output_soon "by that word: $address" chosen_place "^Home"; sleep 1.2; expect "found there, it still is" "$(chosen_place)" "$(printf 'Home\t59.4 18.2')"; done
for _ in $(seq 30); do press_key $TAB; done; expect_none "no address, no coordinates" 'Made-up|bench|59\.4' <(cat "$CONFIG" "$TEST_DIR/bin/curl") "$TEST_DIR/focus"; expect "the keyboard's been there" "$(grep -ac "Home" "$TEST_DIR/focus" | sed 's/^[1-9].*/yes/')" yes; screenshot Virtual-1 atlas-home; press_key $ESC

echo "== in the theme's colours"
stop_bar; : >"$TEST_DIR/requests"; rm -rf "$TEST_DIR/cache/ostrobar"; THEMED=true configure_atlas; start_bar; ostrobar atlas toggle; expect_output_soon "where the data is" 'cat "$TEST_DIR/requests"' "openfreemap.org/planet$"; expect_output_soon "the map in the theme's colours fetches its data" 'cat "$TEST_DIR/requests"' "/planet/made/13/"
sleep 1.2; screenshot Virtual-1 atlas-themed; expect "dark, as the theme" "$(picture_brightness atlas-themed $MAP_AREA)" dark; expect "no tiles with it" "$(grep -c '\.png$' "$TEST_DIR/requests")" 0
press_key 104 104; sleep 1.5; screenshot Virtual-1 atlas-themed-near; expect "each of the data once" "$(grep -c '\.pbf$' "$TEST_DIR/requests" | sed 's/^[1-9].*/some/') $(grep '\.pbf$' "$TEST_DIR/requests" | sort | uniq -d)" "some "; expect "and where it is" "$(grep -c 'planet$' "$TEST_DIR/requests")" 1
: >"$TEST_DIR/requests"; press_key 104; sleep 1; expect "closer still: from what's here" "$(cat "$TEST_DIR/requests")" ""; ostrobar atlas scheme light >/dev/null; sleep 1; screenshot Virtual-1 atlas-themed-light; expect "the map in the theme's colours is light after 'atlas scheme light'" "$(picture_brightness atlas-themed-light $MAP_AREA)" light; expect "from the same" "$(cat "$TEST_DIR/requests")" ""
expect "who made it" "$(move_focus_to OpenMapTiles $TAB)" "label: © OpenStreetMap contributors  ·  OpenFreeMap  ·  © OpenMapTiles"; press_key $ESC
expect_none "the keyboard goes to what's there" "focus: no" "$REPO/crates/protocol/src" "$BAR_LOG"
finish 'atlas: the search: curl: \(6\)' 'atlas: where the computer is: .*not allowed'
