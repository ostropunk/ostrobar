# bash tests/vm/updates.sh: package updates, with stand-ins for what checks, installs and tells of them, and a real terminal.
(cd "$(dirname "$0")/../.." && cargo build --release 2>&1 | grep -E "^error" -A6; exit "${PIPESTATUS[0]}") || { echo "it doesn't build"; exit 1; }
. "$(dirname "$0")/probe.sh"
trap 'end; kill $LISTENS 2>/dev/null; pkill -f "class ostrobar-[u]pdates"; rm -rf "${T:?}"' EXIT
# soon COMMAND WANTED [TENTHS]: runs COMMAND until it prints WANTED or the time is up, and prints what it said last
soon() { for _ in $(seq "${3:-60}"); do [ "$(eval "$1")" = "$2" ] && break; sleep 0.1; done; eval "$1"; }
there() { o bar pills | python3 -c "import json, sys; t = next((p for p in json.load(sys.stdin) if p['pill'] == 'updates'), None); print($1)"; }
shown() { there 't is not None and t["width"] > 0'; }
asked() { grep -c "$1" "$T/asked"; }
windows() { timeout 5 hyprctl clients -j | python3 -c 'import json, sys; print(*[c["title"] for c in json.load(sys.stdin) if c["class"] == "ostrobar-updates"])'; }
mkdir "$T/bin"; : >"$T/asked"; : >"$T/said"; : >"$T/why"
cat >"$T/bin/checkupdates" <<S
#!/bin/sh
echo "checkupdates \$*" >>"$T/asked"; sleep 0.7
[ -e "$T/once" ] && { rm "$T/once"; echo 'error: locked' >&2; exit 1; }
[ -s "$T/why" ] && { cat "$T/why" >&2; exit 1; }
[ -s "$T/repositories" ] || exit 2
cat "$T/repositories"
S
cat >"$T/bin/yay" <<S
#!/bin/sh
echo "yay \$*" >>"$T/asked"
case \$1 in -Syu) echo "installing"; : >"$T/repositories"; : >"$T/aur" ;; *) [ -s "$T/aur" ] || exit 1; cat "$T/aur" ;; esac
S
printf '#!/bin/sh\necho "sudo $*" >>"%s/asked"\n' "$T" >"$T/bin/sudo"
printf '#!/bin/sh\necho "$*" >>"%s/said"\n' "$T" >"$T/bin/notify-send"
chmod +x "$T"/bin/*; export PATH=$T/bin:$PATH TERMINAL=
printf 'firefox 133.0-1 -> 134.0-1\nlibreoffice-fresh-a-long-name-of-a-package 24.8.3.2-1 -> 24.8.4.2.r1207.g5a42dd56-1\n' >"$T/repositories"; echo 'ostro-git r12.abc -> r14.def' >"$T/aur"
K=$T/state/ostrobar/pills/updates; mkdir -p "$K"; python3 - "$K/updates.json" <<'P'
import json, sys, time
one = lambda name, a, b: {"name": name, "from": a, "to": b}
json.dump({"checked": int(time.time() - 60) * 1000, "repositories": [one("firefox", "133.0-1", "134.0-1"), one("libreoffice-fresh-a-long-name-of-a-package", "24.8.3.2-1", "24.8.4.2.r1207.g5a42dd56-1")],
    "aur": [one("ostro-git", "r12.abc", "r14.def")], "helper": "yay", "errors": [], "told": ["firefox", "libreoffice-fresh-a-long-name-of-a-package", "ostro-git"]}, open(sys.argv[1], "w"))
P
config <<<'{ "bar": { "left": ["clock", "updates"] }, "hoverPeek": true }'
begin

echo "== what was found before it started"
ok "isn't shown: it may be updated by now" "$(o updates count) $(shown)" "0 False"

echo "== by itself, a minute after it started"
ok "not at once" "$(asked .)" 0
ok "it checks" "$(soon 'asked checkupdates' 1 650)" 1; ok "the AUR too" "$(soon 'asked "yay -Qua"' 1)" 1; sleep 1; ok "nothing's new: nothing's said" "$(cat "$T/said")" ""
ok "how many" "$(o updates count)" 3; ok "it's on the bar" "$(shown)" True; shot Virtual-1 updates-tab
AT="$(there 'round(t["x"] + t["width"] / 2), round(t["y"] + t["height"] / 2)')"; listen; click $AT; sleep 0.6; shot Virtual-1 updates-card
ok "when, and by what" "$(reach 'checked' $LEFT | sed 's/[0-9][0-9]*:[0-9][0-9]/TIME/')" "label: 3 updates, checked TIME, yay"
ok "the repositories" "$(reach Repositories)" "label: Repositories, 2"; ok "one of them" "$(reach firefox)" "label: firefox, from 133.0-1 to 134.0-1"
ok "the AUR" "$(reach AUR)" "label: AUR, 1"; ok "and its one" "$(reach ostro)" "label: ostro-git, from r12.abc to r14.def"; key $ESC; point 900 600

echo "== ↻"
echo 'vim 9.1-1 -> 9.2-1' >>"$T/repositories"; listen; click $AT; reach "Check for updates" $TAB >/dev/null; announced >/dev/null; key $SPACE; shot Virtual-1 updates-checking
ok "a new one is found" "$(soon 'o updates count' 4)" 4; sleep 0.3; ok "and it's said" "$(announced | sed 's/[0-9][0-9]*:[0-9][0-9]/TIME/')" "checking…;4 updates, checked TIME, yay"; ok "and told" "$(soon 'cat "$T/said"' '-a ostrobar -i system-software-update -- 4 updates vim')" "-a ostrobar -i system-software-update -- 4 updates vim"; key $ESC; point 900 600

echo "== a check that fails"
N=$(asked checkupdates); touch "$T/once"; o updates check >/dev/null
ok "once: it's tried again" "$(soon 'asked checkupdates' $((N + 2)))" $((N + 2)); sleep 1.5; ok "and nothing is said of it" "$(o updates count) $(listen; o bar navTo updates >/dev/null; sleep 0.6; on)" "4 button: Updates, 4"; key $ESC
echo 'error: no network' >"$T/why"; o updates check >/dev/null; ok "only the AUR's are known" "$(soon 'o updates count' 1)" 1
: >"$T/aur"; o updates check >/dev/null; ok "none, and it's on the bar all the same" "$(soon 'o updates count' 0) $(shown)" "0 True"
o bar navTo updates >/dev/null; sleep 0.6; ok "it says why" "$(on)" "button: Updates, checkupdates: error: no network"; key $ESC; click $AT; sleep 0.6; shot Virtual-1 updates-failed; point 900 600; key $ESC
: >"$T/why"; echo 'ostro-git r12.abc -> r14.def' >"$T/aur"; o updates check >/dev/null; ok "it works again" "$(soon 'o updates count' 4)" 4; sleep 0.5; ok "and those aren't told again" "$(wc -l <"$T/said")" 1

echo "== the update"
N=$(asked checkupdates); point 900 600; listen; click $AT; reach "Update\$" $TAB >/dev/null; key $SPACE
ok "a terminal" "$(soon windows Updates)" Updates; ok "the card is closed" "$(soon 'there "t and t[\"open\"]"' None)" None; ok "it ran" "$(soon 'asked "yay -Syu"' 1)" 1
ok "it's checked again" "$(soon 'asked checkupdates' $((N + 1)))" $((N + 1)); ok "nothing waits: it's gone from the bar" "$(soon shown False)" False; shot Virtual-1 updates-terminal
ok "the terminal waits" "$(windows)" Updates; point 900 600; key $ENTER; ok "for Enter" "$(soon windows "")" ""

echo "== without a helper, and very many"
for i in $(seq 700); do echo "package-$i 1.$i-1 -> 2.$i-1"; done >"$T/repositories"; echo 'ostro-git r12.abc -> r14.def' >"$T/aur"
config <<<'{ "bar": { "left": ["clock", { "updates": { "helper": "none" } }] }, "language": "sv" }'
sleep 1.5; o updates check >/dev/null; ok "the AUR isn't asked" "$(soon 'o updates count' 700)" 700
click $AT; sleep 1; shot Virtual-1 updates-many; ok "a card all the same" "$(there 't["open"]')" full
key $ESC; o updates update >/dev/null; ok "by pacman" "$(soon 'asked "sudo pacman -Syu"' 1)" 1; soon windows Uppdateringar >/dev/null; key $ENTER
grep -iE 'warn|error|panick|refus|isn.t drawn' "$LOG" | sort | uniq -c | cut -c1-170 | head
echo "$BAD failed"
