#!/bin/sh
# Restart the bar: stop this ostrobar (and what it started), then start it again through Hyprland, so it
# has Hyprland's environment as at login (elements/scripts/restart.sh, which the bar also runs itself
# after an update reaches it).
exec sh "$(dirname "$(readlink -f "$0")")/../elements/scripts/restart.sh" "$@"
