#!/usr/bin/env bash
# A move while the weather is fetching isn't lost: the bar's place set to A, then to B while A's
# forecast is still coming (no cache for either, so it's a real fetch); B's forecast is fetched
# (it was dropped: A's forecast stayed, under B's name). A fetch is quick, so the network is made
# slow (1.5 s, tc netem) while it runs: needs sudo without a password (the VM) and tc, the weather
# pill on the bar and the network (else: skipped). Sets the bar's place and puts it back.
#     tests/weathermove_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
grep -q '"weather"' <<<"$(ipc bar pills 2>/dev/null)" || { echo "skip: the weather pill isn't on the bar"; exit 0; }
command -v tc >/dev/null && sudo -n true 2>/dev/null || { echo "skip: needs tc and sudo without a password"; exit 0; }
dev=$(ip route show default | awk '{print $5; exit}')
[ -n "$dev" ] || { echo "skip: no network"; exit 0; }
cache=${XDG_CACHE_HOME:-$HOME/.cache}/ostrobar
was=$(ipc location get)
read -r -a w <<<"$was"; n=${#w[@]}
was_name=${w[*]:0:n-2}; was_lat=${w[n-2]}; was_lon=${w[n-1]}
slow_off() { sudo -n tc qdisc del dev "$dev" root 2>/dev/null; }
# (the place put back once the test's own are kept: each is written by a process of its own)
put_back() { slow_off; sleep 2; ipc location set "$was_name" "$was_lat" "$was_lon" >/dev/null; sleep 2; }
trap put_back EXIT
bad=0
check() { if [ "$2" = 0 ]; then echo "ok   $1"; else echo "FAIL $1"; bad=1; fi; }

# two places no forecast has been kept for (A: Uppsala, B: Luleå; a little off, so the cache is new)
# (ending in 1: the bar writes 59.81 for 59.810, and A's fetch is found by its --lat)
off=$(( RANDOM % 900 + 100 ))1
alat=59.8$off; alon=17.6$off; blat=65.5$off; blon=22.1$off
rm -f "$cache"/weather-*-"$(printf %.3f "$alat")"-*.json "$cache"/weather-*-"$(printf %.3f "$blat")"-*.json
sudo -n tc qdisc add dev "$dev" root netem delay 1500ms || { echo "skip: tc netem refused"; exit 0; }
ipc location set "Uppsala" "$alat" "$alon" >/dev/null
for _ in $(seq 1 50); do pgrep -f "weather.py --lat $alat" >/dev/null && break; sleep 0.2; done
pgrep -f "weather.py --lat $alat" >/dev/null || { echo "FAIL A's fetch never started"; exit 1; }
ipc location set "Luleå" "$blat" "$blon" >/dev/null        # (while A's is still coming)
sleep 1; slow_off
for _ in $(seq 1 80); do ls "$cache"/weather-*-"$(printf %.3f "$blat")"-*.json >/dev/null 2>&1 && break; sleep 0.5; done
ls "$cache"/weather-*-"$(printf %.3f "$blat")"-*.json >/dev/null 2>&1; check "B's forecast fetched after a move during A's fetch" $?
rm -f "$cache"/weather-*-"$(printf %.3f "$alat")"-*.json "$cache"/weather-*-"$(printf %.3f "$blat")"-*.json
exit $bad
