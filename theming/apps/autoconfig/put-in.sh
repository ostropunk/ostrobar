#!/bin/sh
# Copies ostrobar's autoconfig files to those of Firefox, Zen, Floorp and Waterfox that are installed. The pacman
# hook runs it as root when one of them has been installed or updated. It is run from
# /usr/local/share/ostrobar-autoconfig, which belongs to root, and never from a home folder.
set -eu
lib=/usr/local/share/ostrobar-autoconfig
for b in /usr/lib/firefox /opt/zen-browser-bin /usr/lib/floorp /opt/waterfox; do
    [ -d "$b/defaults/pref" ] || continue
    # A browser can only have one autoconfig file. Leave it alone if it has another, as LibreWolf does.
    if grep -ls 'general\.config\.filename' "$b"/defaults/pref/*.js | grep -qv '/ostrobar-autoconfig\.js$'; then
        echo "$b has an autoconfig of its own: left alone" >&2
        continue
    fi
    install -m644 -o root -g root "$lib/autoconfig.js" "$b/defaults/pref/ostrobar-autoconfig.js"
    install -m644 -o root -g root "$lib/ostrobar.cfg" "$b/ostrobar.cfg"
done
