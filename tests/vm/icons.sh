# bash tests/vm/icons.sh: the apps' own icons, in a tab and a card: by id, name and path, and what's shown when there's none.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'stop_bar; rm -rf "${TEST_DIR:?}"' EXIT
mkdir -p "$TEST_DIR/config/ostrobar/pills"; cp -r "$REPO/tests/vm/recorded" "$TEST_DIR/config/ostrobar/pills/"
export MESSAGE_LOG=$TEST_DIR/heard RECORDINGS=$TEST_DIR
python3 - "$TEST_DIR/icons.jsonl" <<'P'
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
with open(sys.argv[1], "w") as file:
    for part, root in (("tab", tab), ("peek", card)):
        print(json.dumps({"msg": "show", "part": part, "view": {"name": "Apps", "root": root}}), file=file)
P
write_config <<<'{ "bar": { "left": [{ "recorded": { "play": "icons" } }] } }'
move_cursor 600 600; start_bar

echo "== in a tab"
screenshot Virtual-1 icons-tab
# The middle of the visible part of each half of the tab. The first has the app's icon, and the second the theme's
distance=$(ostrobar bar pills | python3 -c '
import json, subprocess, sys
tab = json.load(sys.stdin)[0]
x, y, width, height = (round(tab[field]) for field in ("x", "y", "width", "height"))
x, y, width, height = x + 4, y + 2, width - 8, height - 4
pixels = subprocess.run(["magick", sys.argv[1], "-crop", f"{width}x{height}+{x}+{y}", "+repage", "-depth", "8", "rgb:-"],
                     capture_output=True, check=True).stdout
pixel = lambda column, row: pixels[(row * width + column) * 3:][:3]
background = pixel(0, height // 2)
is_drawn = lambda column, row: sum(abs(value - background_value) for value, background_value in zip(pixel(column, row), background)) > 60
def middle(columns):
    rows = [row for row in range(height) if any(is_drawn(column, row) for column in columns)]
    return (rows[0] + rows[-1]) / 2
print(abs(middle(range(width // 2)) - middle(range(width // 2, width))))' "$SHOTS/icons-tab.png")
expect "level with the theme's icon (${distance:-?} px apart)" "$(python3 -c "print(float('${distance:-99}') <= 1.5)")" True

echo "== in a card"
ostrobar recorded peek recorded >/dev/null; sleep 1; expect "the card with the icons is open" "$(card_state)" '"open":"peek"'
screenshot Virtual-1 icons-card
grep -iE 'warn|error|panick' "$BAR_LOG" | sort | uniq -c | cut -c1-170 | head
echo "$FAILED_COUNT failed"
