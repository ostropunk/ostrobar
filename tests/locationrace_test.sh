#!/usr/bin/env bash
# The bar's place set several times quickly: the one set last is kept, in the bar and in the keyring
# (each set writes it with privateplace.py; written at once, the write that finished last won).
# Where the bar runs with an unlocked keyring (the VM); the place put back as it was.
#     tests/locationrace_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
was=$(ipc location get)
read -r -a w <<<"$was"
n=${#w[@]}
wname="${w[*]:0:n-2}"; wlat=${w[n-2]}; wlon=${w[n-1]}
trap 'ipc location set "$wname" "$wlat" "$wlon" >/dev/null; sleep 3' EXIT
bad=0
is() { if [ "$2" = "$3" ]; then echo "ok   $1: $2"; else echo "FAIL $1: \"$2\", not \"$3\""; bad=1; fi; }

# 16 at once (the keyring takes them in its own order), then the last one while they're being written
for i in $(seq 1 4); do
    for p in "Luleå 65.58 22.15" "Malmö 55.6 13.0" "Göteborg 57.7 11.97" "Umeå 63.83 20.26"; do
        set -- $p; ipc location set "$1" "$2" "$3" >/dev/null &
    done
done
wait
ipc location set Visby 57.64 18.3 >/dev/null
for _ in $(seq 1 30); do [ "$(ipc location get)" = "Visby 57.64 18.3" ] && break; sleep 0.5; done
sleep 4      # (every write done)
is "the bar's place" "$(ipc location get)" "Visby 57.64 18.3"
is "in the keyring" "$(python3 -I elements/scripts/privateplace.py get location 10 | python3 -c 'import json,sys; p=json.load(sys.stdin); print(p["name"], p["lat"], p["lon"])')" "Visby 57.64 18.3"
exit $bad
