#!/bin/bash
# compare.sh <before dir> <after dir>: for every shot in both, how many pixels differ and where
# (the bounding box), plus diff/<name>.png: the after shot with the changed pixels in red.
# Live content (the clock, counts, SL minutes, music progress, the window behind a card) always
# differs; look at the red overlay to see whether anything else did.
A=${1:?usage: compare.sh <before dir> <after dir>}; B=${2:?}; D="$B/diff"; mkdir -p "$D"
for f in "$A"/*.png; do
    n=$(basename "$f"); [ -f "$B/$n" ] || { echo "only in $A: $n"; continue; }
    px=$(magick compare -metric AE "$f" "$B/$n" null: 2>&1 | cut -d' ' -f1)
    magick compare "$f" "$B/$n" -compose src -highlight-color red -lowlight-color none "$D/mask-$n" 2>/dev/null
    box=$(magick "$D/mask-$n" -trim info: 2>/dev/null | cut -d' ' -f3,4)
    magick "$B/$n" "$D/mask-$n" -compose over -composite "$D/$n"; rm -f "$D/mask-$n"
    printf "%-28s %10s px   %s\n" "$n" "$px" "$( [ "$px" = 0 ] && echo identical || echo "$box")"
done
