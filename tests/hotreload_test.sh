#!/usr/bin/env bash
# Every pill on the bar survives a hot reload: an update reaches a running bar as changed files, and
# Quickshell reloads them in place (no restart). A pill can load at a start and still fail then (an
# inline component wasn't found after a reload: "MapPane is not a type", and the map left the bar).
#
#     tests/hotreload_test.sh [pill …]           (where the bar runs: the VM; default every pill on the bar)
#     tests/hotreload_test.sh --update <old-dir>   an update arriving: the bar started on the old version
#
# --update: what reaches your own bar when you merge. <old-dir> is an older version of the bar's folder
# (git archive <rev> | tar -x -C <old-dir>; the VM's checkout may not have the revision: make it where
# it is and copy it over). The QML, JS and JSON files that differ are swapped for the old ones (and the
# new-only ones taken out), the bar restarted on that; then the new ones written in place, as an update
# does; then every pill there before must still be there, without a load error. (A plain reload doesn't
# show everything: an inline component that was new in the update wasn't found, though it reloads fine
# once the bar started with it.) The folder is as it was at the end either way.
#
# For each pill: a comment line added to each of its QML files, in place (the same file, as an update
# writes it: a new file in its place, as `sed -i` makes, isn't seen at all; the same text again doesn't
# reload), then once the bar has loaded again: no load error in the log ("is not a type", "no pill", "couldn't be made", a failed
# configuration), and the pill still on the bar (ipc call bar pills). Then the files put back as they were
# (and the bar reloaded with them). Exit 1 on a failure.
# The bar runs with OSTROBAR_RELOAD=hot meanwhile (it would restart on a change otherwise: config "reload"),
# and is restarted as usual at the end.
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
restart OSTROBAR_RELOAD=hot >/dev/null 2>&1
trap 'restart >/dev/null 2>&1' EXIT

# the bar's pills as JSON, asked again until it answers (just after a start or a reload it says nothing
# for a moment). Only the JSON line: in a C locale Quickshell writes a warning about it to stdout first.
pills_json() {
    local out
    for _ in $(seq 1 40); do
        out=$(ipc bar pills 2>/dev/null | grep '^\[')
        [ -n "$out" ] && { printf '%s' "$out"; return 0; }
        sleep 0.5
    done
    return 1
}
# Quickshell can keep the old generation alive after a reload and never make the new one current: its
# IPC then answers "Not ready to accept queries yet" for good, whatever the pill (its reload popup, stuck
# under the bar, 2026-12-02; shell.qml now keeps it away). That's not the pill: say so and stop.
stuck() {
    ipc bar pills 2>&1 | grep -q "Not ready to accept queries" || return 1
    echo "STOP the bar's IPC is stuck at \"Not ready to accept queries yet\" after a reload: Quickshell holds a"
    echo "     second generation (its reload popup, which shell.qml keeps away: is that gone?). Restart the bar."
    exit 2
}
if [ "${1:-}" = --update ]; then
    old=${2:?"--update <old-dir>"}; [ -d "$old" ] || { echo "no folder $old"; exit 2; }
    keep=$(mktemp -d)
    # the files that differ: "changed", "new" (only in the new version) or "gone" (only in the old)
    python3 - "$old" "$SHELL_DIR" > "$keep/diff" <<'PY'
import filecmp, pathlib, sys
old, new = map(pathlib.Path, sys.argv[1:3])
ext = {".qml", ".js", ".json", ".frag", ".qsb"}
skip = {".git", "tests", "devtools", "docs", "tmp"}
def files(root):
    return {p.relative_to(root) for p in root.rglob("*")
            if p.is_file() and p.suffix in ext and not skip & set(p.relative_to(root).parts)}
o, n = files(old), files(new)
for r in sorted(o & n):
    if not filecmp.cmp(old / r, new / r, shallow=False): print("changed", r)
for r in sorted(n - o): print("new", r)
for r in sorted(o - n): print("gone", r)
PY
    count=$(wc -l < "$keep/diff")
    [ "$count" -gt 0 ] || { echo "nothing differs from $old"; rm -rf "$keep"; exit 0; }
    echo "$count files differ; the bar started on the old version …"
    mkdir -p "$keep/new"
    while read -r kind rel; do              # the new version kept, the old one put in
        case $kind in
            changed) mkdir -p "$keep/new/$(dirname "$rel")"; cp -p "$SHELL_DIR/$rel" "$keep/new/$rel"; cat "$old/$rel" > "$SHELL_DIR/$rel" ;;
            new)     mkdir -p "$keep/new/$(dirname "$rel")"; mv "$SHELL_DIR/$rel" "$keep/new/$rel" ;;
            gone)    mkdir -p "$SHELL_DIR/$(dirname "$rel")"; cp -p "$old/$rel" "$SHELL_DIR/$rel" ;;
        esac
    done < "$keep/diff"
    restart OSTROBAR_RELOAD=hot >/dev/null 2>&1; sleep 6
    mapfile -t pills < <(pills_json | python3 -c 'import json,sys
print("\n".join(sorted({p["type"] for p in json.load(sys.stdin)})))' 2>/dev/null)
    echo "${#pills[@]} pills on the old version; the update written in …"
    mark=$(log_lines); before=$(loads)
    # the update, in place: new files first, then the changed ones rewritten (a changed file starts the
    # reload, and Quickshell doesn't watch a file it never loaded: a new one written after the reload
    # began is never seen, a race the test made, not the bar; a real update restarts the bar anyway)
    while read -r kind rel; do
        case $kind in
            changed) cat "$keep/new/$rel" > "$SHELL_DIR/$rel"; touch -r "$keep/new/$rel" "$SHELL_DIR/$rel" ;;
            new)     mv "$keep/new/$rel" "$SHELL_DIR/$rel" ;;
            gone)    rm -f "$SHELL_DIR/$rel" ;;
        esac
    done < <(grep '^new ' "$keep/diff"; grep -v '^new ' "$keep/diff")
    rm -rf "$keep"
    wait_reload "$before" 2>/dev/null || echo "(no reload seen: is the bar running?)"
    sleep 3
    errs=$(log | tail -n +"$((mark + 1))" | grep -E "is not a type|no pill |couldn't be made|Failed to load configuration" | sort -u | head -5)
    pills_json >/dev/null || stuck
    now=$(pills_json | python3 -c 'import json,sys; print(" ".join(sorted({p["type"] for p in json.load(sys.stdin)})))' 2>/dev/null)
    bad=0
    for pill in "${pills[@]}"; do
        case " $now " in *" $pill "*) echo "ok   $pill" ;; *) echo "FAIL $pill: gone after the update"; bad=$((bad + 1)) ;; esac
    done
    [ -n "$errs" ] && { echo "FAIL load errors:"; echo "$errs"; bad=$((bad + 1)); }
    echo; [ "$bad" = 0 ] && echo "the update reloads cleanly" || echo "$bad failures after the update"
    [ "$bad" = 0 ]; exit
fi

pills=("$@")
if [ ${#pills[@]} -eq 0 ]; then
    mapfile -t pills < <(pills_json | python3 -c 'import json,sys
seen = []
for p in json.load(sys.stdin):
    if p["type"] not in seen: seen.append(p["type"])
print("\n".join(seen))' 2>/dev/null)
fi
[ ${#pills[@]} -gt 0 ] || stuck || { echo "FAIL no pills on the bar (is it running?)"; exit 1; }

bad=0
for pill in "${pills[@]}"; do
    dir="$SHELL_DIR/pills/$pill"
    [ -d "$dir" ] || { echo "skip $pill (not a folder of the bar's: one of yours?)"; continue; }
    [ -n "$(find "$dir" -name '*.qml' -print -quit)" ] || { echo "skip $pill (no QML: a Python pill's script starts again instead)"; continue; }
    mark=$(log_lines); before=$(loads)
    keep=$(mktemp -d); n=0
    while IFS= read -r -d '' f; do              # a comment line added: a change, as an update makes
        cp -p "$f" "$keep/$n"; printf '%s\n' "$f" >> "$keep/list"; n=$((n + 1))
        printf '\n// hotreload_test\n' >> "$f"
    done < <(find "$dir" -name '*.qml' -print0)
    reloaded=1; wait_reload "$before" 2>/dev/null || reloaded=0
    sleep 1.5                                   # (its boxes made again)
    errs=$(log | tail -n +"$((mark + 1))" | grep -E "is not a type|no pill \"$pill\"|\"$pill\" couldn't be made|Failed to load configuration" | head -3)
    there=$(pills_json | python3 -c "import json,sys; print(any(p['type'] == '$pill' for p in json.load(sys.stdin)))" 2>/dev/null)
    # put back as it was (the same file, written in place), and the bar reloaded with it
    before=$(loads); n=0
    while IFS= read -r f; do cat "$keep/$n" > "$f"; touch -r "$keep/$n" "$f"; n=$((n + 1)); done < "$keep/list"
    rm -rf "$keep"; wait_reload "$before" 2>/dev/null; sleep 1
    if [ "$reloaded" = 0 ]; then echo "FAIL $pill: no reload seen"; bad=$((bad + 1)); continue; fi
    [ "$there" = True ] || stuck
    if [ -n "$errs" ] || [ "$there" != True ]; then
        echo "FAIL $pill: ${errs:-not on the bar after the reload}"
        bad=$((bad + 1))
    else
        echo "ok   $pill"
    fi
done
echo; [ "$bad" = 0 ] && echo "every pill reloads" || echo "$bad pills fail a hot reload"
[ "$bad" = 0 ]
