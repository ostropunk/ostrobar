# bash trial/two.sh gtk|egui: a second screen, at scale 1.5, and the drawing's tree
. ~/dev/rs/trial/probe.sh
hyprctl output create headless TWO >/dev/null; sleep 1; hyprctl eval 'hl.monitor({output="TWO", mode="1920x1080@60", position="1280x0", scale=1.5})' >/dev/null; sleep 1
hyprctl monitors | grep -E "^Monitor|scale"
begin $1 || exit 1
say open 1 full; sleep 1; timeout 20 python3 ~/dev/rs/trial/musts_orca.py tree | grep -A30 "14°'" | grep -E "area|degrees|The temp|slider|progress"
to 2350 16; sleep 1; timeout 10 grim -o TWO $SHOTS/$1-two.png; timeout 10 grim -o Virtual-1 $SHOTS/$1-one.png
end; hyprctl output remove TWO >/dev/null
