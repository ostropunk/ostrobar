# bash tests/vm/readme.sh: takes the pictures for the README, with made-up music, events and weather. It isn't a test. Look at the pictures.
# With OWN=FOLDER, the music is what is in FOLDER/music, and the wallpapers are FOLDER/themes/everforest-dark.jpg and so on. Only use what may be
# shown to everybody.
# khal and MPD are the real ones, and the weather service is a stand-in. Needs hyprpaper for the wallpaper, which is drawn here.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"; S=README
trap 'end; kill $MPD $MPRIS $WALL 2>/dev/null; pointer false; noscreen $S; rm -rf "${T:?}"' EXIT
mkdir -p "$T/bin" "$T/config/khal" "$T/music" "$T/mpd/playlists" "$T/calendars"/{home,work}

# ── the weather: a cold day that gets warmer, with some snow ──
cat >"$T/bin/curl" <<'C'
#!/bin/sh
cat >/dev/null; python3 - <<'P'
import json, math, time
start = int(time.time() // 3600) * 3600
def step(i):
    at, hour = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(start + i * 3600)), time.localtime(start + i * 3600).tm_hour
    snow = 4 <= i < 8 or 50 <= i < 60
    return {"time": at, "data": {"air_temperature": round(-2 + i / 40 + 3 * math.sin((hour - 9) / 24 * 2 * math.pi), 1), "wind_speed": 3.2, "wind_from_direction": 200,
            "wind_speed_of_gust": 6.1, "precipitation_amount_mean": 0.6 if snow else 0, "probability_of_precipitation": 80 if snow else 5, "relative_humidity": 81,
            "symbol_code": 25 if snow else (1, 2, 3, 6)[i // 9 % 4]}}
print(json.dumps({"timeSeries": [step(i) for i in range(8 * 24)]}), end="\n200")
P
C
chmod +x "$T/bin/curl"; export PATH=$T/bin:$PATH

# ── the calendar ──
cat >"$T/config/khal/config" <<K
[calendars]
[[all]]
path = $T/calendars/*
type = discover
[sqlite]
path = $T/khal.db
[locale]
timeformat = %H:%M
dateformat = %Y-%m-%d
longdateformat = %Y-%m-%d
datetimeformat = %Y-%m-%d %H:%M
longdatetimeformat = %Y-%m-%d %H:%M
K
echo Home >"$T/calendars/home/displayname"; echo "#4986E7FF" >"$T/calendars/home/color"
echo Work >"$T/calendars/work/displayname"; echo "#E0A030FF" >"$T/calendars/work/color"
python3 - "$T/calendars" <<'P'
import datetime as dt, pathlib, sys
all = [("work", 0, "09:00", "09:30", "Morning meeting", ""), ("home", 0, "12:00", "13:00", "Lunch with Ada", "Café Made-up"), ("home", 0, "18:00", "19:30", "Choir", "The old school"),
       ("work", 1, "10:00", "11:00", "Plan the spring", ""), ("home", 2, "14:00", "14:45", "Dentist", "Main street 1"), ("home", 4, "19:00", "21:00", "Concert", "The town hall"),
       ("work", 6, "13:00", "15:00", "Workshop", ""), ("home", 9, "11:00", "12:00", "Skating", "The lake"), ("home", -3, "17:00", "18:00", "Choir", ""), ("work", -5, "09:00", "10:00", "Review", "")]
for i, (calendar, day, start, end, title, place) in enumerate(all):
    day = (dt.date.today() + dt.timedelta(days=day)).strftime("%Y%m%d")
    lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//readme//EN", "BEGIN:VEVENT", f"UID:r{i}", "DTSTAMP:20260101T000000Z", f"DTSTART:{day}T{start.replace(':', '')}00",
             f"DTEND:{day}T{end.replace(':', '')}00", f"SUMMARY:{title}", *([f"LOCATION:{place}"] if place else []), "END:VEVENT", "END:VCALENDAR", ""]
    (pathlib.Path(sys.argv[1]) / calendar / f"r{i}.ics").write_text("\r\n".join(lines))
P

# ── the music ──
if [ -d "$OWN/music" ]; then cp -r "$OWN"/music/* "$T/music/"; else
n=0; for title in "Snow on the Harbour" "Lanterns" "The Last Ferry" "Paper Boats" "Quiet Streets" "North Window" "Copper Morning" "Home by Eleven"; do n=$((n + 1))
    ffmpeg -v error -f lavfi -i "sine=frequency=$((200 + n * 20)):duration=$((170 + n * 13))" -ar 44100 -sample_fmt s16 -metadata title="$title" -metadata artist="The Made-up Band" \
        -metadata album="Winter Harbour" -metadata date=2026 -metadata track="$n" "$T/music/0$n.flac"; done
magick -size 600x600 gradient:'#31507a'-'#e8a55c' -fill '#f6e3b4' -draw 'circle 420,300 420,235' -fill '#1f3350' -draw 'polygon 0,600 0,470 170,380 300,470 440,410 600,500 600,600' \
    -fill '#16263d' -draw 'polygon 210,520 390,520 360,560 240,560' -draw 'polygon 295,400 295,510 230,510' "$T/music/cover.jpg"
fi
printf 'music_directory "%s/music"\nplaylist_directory "%s/mpd/playlists"\ndb_file "%s/mpd/db"\nbind_to_address "127.0.0.1"\nport "6611"\naudio_output {\n    type "null"\n    name "nobody"\n}\n' "$T" "$T" "$T" >"$T/mpd.conf"
export MPD_HOST=127.0.0.1 MPD_PORT=6611
mpd --no-daemon "$T/mpd.conf" >"$T/mpd.log" 2>&1 & MPD=$!
sleep 4; python3 - <<'P'
import socket
s = socket.create_connection(("127.0.0.1", 6611), 5); f = s.makefile("rw"); f.readline()
for c in ('add "/"', "play 1", "seekcur 74"):
    f.write(c + "\n"); f.flush(); print("    ", c, f.readline().strip())
P
mpd-mpris -host 127.0.0.1 -port 6611 >/dev/null 2>&1 & MPRIS=$!

# ── the screen, and the wallpaper: hills in the bar's own colours ──
pointer() { timeout 5 hyprctl eval "hl.config({ cursor = { invisible = $1 } })" >/dev/null; }
pointer true; screen $S 2400x1500@60 5000x0 2
# paper THEME: shows its wallpaper, or hills that are drawn here
paper() { kill $WALL 2>/dev/null; if [ -e "$OWN/themes/${1/\//-}.jpg" ]; then cp "$OWN/themes/${1/\//-}.jpg" "$T/paper.jpg"; else
    magick -size 2400x1500 gradient:'#2b3a42'-'#7a8f78' -fill '#3d4f4a' -draw 'path "M 0,1060 C 450,860 750,980 1140,1080 S 1950,920 2400,1030 L 2400,1500 0,1500 Z"' \
        -fill '#27332f' -draw 'path "M 0,1300 C 390,1200 780,1360 1230,1270 S 2070,1220 2400,1330 L 2400,1500 0,1500 Z"' "$T/paper.jpg"; fi
    printf 'splash = false\nwallpaper {\n    monitor = %s\n    path = %s\n    fit_mode = cover\n}\n' $S "$T/paper.jpg" >"$T/hyprpaper.conf"
    hyprpaper -c "$T/hyprpaper.conf" >"$T/hyprpaper.log" 2>&1 & WALL=$!; sleep 2; }
conf() { config <<<"{ \"theme\": \"$1\", \"language\": \"en\", \"location\": { \"name\": \"Stockholm\", \"lat\": 59.33, \"lon\": 18.07 }, \"monitors\": { \"Virtual-1\": false },
  \"dateTime\": { \"clock\": \"24\" }, \"bar\": { \"left\": [\"workspaces\", { \"music\": [\"music\"] }], \"center\": [\"clock\", { \"calendar\": { \"folder\": \"$T/calendars\" } }, \"weather\"], \"right\": [\"system\", \"notification\", \"settings\"] } }"; }
# where PILL: the middle of its tab
where() { o bar pills | python3 -c 'import json, sys
t = next(p for p in json.load(sys.stdin) if p["pill"] == sys.argv[1]); print(round(5000 + t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2))' "$1"; }
take() { grim -o $S "$T/$1.png"; magick "$T/$1.png" -quality 80 -define webp:method=6 "$SHOTS/$1.webp"; }
# picture THEME PILL: a picture of the bar in this theme, with the pill's card open
picture() { paper "$1"; conf "$1"; begin; point 5600 740; sleep 4; click $(where "$2"); point 5600 740; sleep 2; take "$2"; end; sleep 0.5; }
picture everforest/dark calendar; picture tokyonight/night music; picture everforest/light weather
grep -a 'warn:\|error:\|panicked' "$LOG" "$T/hyprpaper.log" | head -5
