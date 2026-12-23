# bash tests/vm/icons.sh: the apps' own icons, in a tab and a card: by id, name and path, and what's shown when there's none.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; rm -rf "${T:?}"' EXIT
mkdir -p "$T/config/ostrobar/pills"; cp -r "$REPO/tests/vm/recorded" "$T/config/ostrobar/pills/"
export HEARD=$T/heard RECORDINGS=$T
python3 - "$T/icons.jsonl" <<'P'
import json, sys
def icon(app, size="body"): return {"type": "appIcon", "app": app, "size": size}
def line(*parts): return {"type": "line", "align": "center", "children": list(parts)}
picture = "/usr/share/icons/hicolor/256x256/apps/kitty.png"
tab = {"type": "line", "gap": 2, "children": [icon("kitty"), icon("nothing-there")]}
card = {"type": "column", "children": [
    line(*(icon("kitty", size) for size in ("body", "title", "display"))),
    line(*(icon(app, "title") for app in (picture, "/no/such.png", "nothing-there", "KITTY"))),
    {"type": "row", "label": "A row that does nothing", "app": "kitty", "icon": "folder"},
    {"type": "row", "label": "Its own fallback", "app": "nothing-there", "icon": "folder"}]}
with open(sys.argv[1], "w") as f:
    for part, root in (("tab", tab), ("peek", card)):
        print(json.dumps({"msg": "show", "part": part, "view": {"name": "Apps", "root": root}}), file=f)
P
config <<<'{ "bar": { "left": [{ "recorded": { "play": "icons" } }] } }'
point 600 600; begin

echo "== in a tab"
shot Virtual-1 icons-tab
# The middle of the visible part of each half of the tab. The first has the app's icon, and the second the theme's
apart=$(o bar pills | python3 -c '
import json, subprocess, sys
t = json.load(sys.stdin)[0]
x, y, w, h = (round(t[k]) for k in ("x", "y", "width", "height"))
x, y, w, h = x + 4, y + 2, w - 8, h - 4
raw = subprocess.run(["magick", sys.argv[1], "-crop", f"{w}x{h}+{x}+{y}", "+repage", "-depth", "8", "rgb:-"],
                     capture_output=True, check=True).stdout
pixel = lambda c, r: raw[(r * w + c) * 3:][:3]
back = pixel(0, h // 2)
seen = lambda c, r: sum(abs(a - b) for a, b in zip(pixel(c, r), back)) > 60
def middle(columns):
    rows = [r for r in range(h) if any(seen(c, r) for c in columns)]
    return (rows[0] + rows[-1]) / 2
print(abs(middle(range(w // 2)) - middle(range(w // 2, w))))' "$SHOTS/icons-tab.png")
ok "level with the theme's icon (${apart:-?} px apart)" "$(python3 -c "print(float('${apart:-99}') <= 1.5)")" True

echo "== in a card"
o recorded peek recorded >/dev/null; sleep 1; ok "it's open" "$(open)" '"open":"peek"'
shot Virtual-1 icons-card
grep -iE 'warn|error|panick' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
