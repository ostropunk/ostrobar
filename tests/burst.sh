#!/bin/bash
# burst.sh <dir> <x,y wxh> <ms> <command…>: screenshots of one region as fast as grim manages
# (~20 ms a frame as ppm) for <ms>, running <command> 80 ms in; then <dir>/sheet.png, every frame
# labelled with its time since the command. For timing animations (open/close, colour switches).
#   burst.sh /tmp/open "0,0 900x520" 900 qs -p ~/.config/quickshell/ostrobar ipc call music toggle
out=$1 geom=$2 ms=$3; shift 3
mkdir -p "$out"; rm -f "$out"/*.ppm "$out"/sheet.png
now() { echo $(( $(date +%s%N) / 1000000 )); }
start=$(( $(now) + 80 ))
( end=$(( start + ms - 80 )); while [ "$(now)" -lt "$end" ]; do grim -t ppm -g "$geom" "$out/$(now).ppm"; done ) &
while [ "$(now)" -lt "$start" ]; do :; done
"$@" >/dev/null
wait
args=()
for f in "$out"/*.ppm; do args+=(-label "$(( $(basename "$f" .ppm) - start )) ms" "$f"); done
magick montage "${args[@]}" -tile 6x -geometry 300x+2+2 -pointsize 14 "$out/sheet.png"
echo "$(ls "$out"/*.ppm | wc -l) frames, $out/sheet.png"
