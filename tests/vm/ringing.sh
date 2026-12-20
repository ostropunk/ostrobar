# For the tests of what rings, after probe.sh: stand-ins for what's heard and seen, and what systemd has.
# $T/notes: what notifications said; $T/played; $T/music: what players were told. `choose again|stop` answers the last one.
: "${T:?loaded by the tests that ring, after probe.sh: not a test of its own}"
PLAYERS=; WAS=$PATH; mkdir "$T/bin"; : >"$T/notes"; : >"$T/played"; : >"$T/music"
cat >"$T/bin/notify-send" <<N
#!/bin/sh
case "\$*" in *" -A "*) asks=1 ;; esac
while [ "\$1" != -- ]; do shift; done; shift; echo "\$*" >>"$T/notes"; echo 4000000000
[ "\$asks" ] || exit 0
echo \$\$ >"$T/last"; n=0
while [ "\$(cat "$T/last")" = \$\$ ] && [ \$((n += 1)) -lt 900 ]; do
    [ -s "$T/choice" ] && { cat "$T/choice"; rm "$T/choice"; exit 0; }
    sleep 0.1
done
sleep 5
N
printf '#!/bin/sh\necho on >>"%s/played"; trap "echo off >>%s/played; exit" TERM; sleep 2 & wait\n' "$T" "$T" >"$T/bin/pw-play"; chmod +x "$T"/bin/*
standins() { export PATH=$T/bin:$WAS; }
choose() { echo "$1" >"$T/choice"; sleep 0.8; }
players() { for p in "one Playing" "two Paused" "playerctld Playing"; do python3 "$REPO/tests/vm/player.py" $p "$T/music" & PLAYERS="$PLAYERS $!"; done; }
units() { systemctl --user list-units --all --plain --no-legend 'ostrobar-rs-*' | awk '$1 ~ /timer$/ && $4 == "waiting" || $1 ~ /service$/ && $3 != "inactive" { print $1, $4 }' | sed 's/-[0-9]*\././' | paste -sd';'; }
nounits() { systemctl --user stop 'ostrobar-rs-timer-*' 'ostrobar-rs-alarm-*' 2>/dev/null; }
sounds() { pgrep -fc "$T/bin/pw-play" | sed 's/[1-9]/on/'; }
said() { paste -sd';' "$1"; : >"$1"; }
