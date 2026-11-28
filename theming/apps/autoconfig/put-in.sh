#!/bin/sh
# Put ostrobar's autoconfig into the install folders of Firefox, Zen, Floorp and Waterfox (whichever
# are there). Run by the pacman hook after one is installed or upgraded, as root, from
# /usr/local/share/ostrobar-autoconfig (root's copy: never from a home folder).
set -eu
lib=/usr/local/share/ostrobar-autoconfig
for b in /usr/lib/firefox /opt/zen-browser-bin /usr/lib/floorp /opt/waterfox; do
    [ -d "$b/defaults/pref" ] || continue
    # a browser can have only one autoconfig: one with its own (LibreWolf's librewolf.cfg) is left alone
    if grep -ls 'general\.config\.filename' "$b"/defaults/pref/*.js | grep -qv '/ostrobar-autoconfig\.js$'; then
        echo "$b has an autoconfig of its own: left alone" >&2
        continue
    fi
    install -m644 -o root -g root "$lib/autoconfig.js" "$b/defaults/pref/ostrobar-autoconfig.js"
    install -m644 -o root -g root "$lib/ostrobar.cfg" "$b/ostrobar.cfg"
done
