#!/usr/bin/env bash
# Tests what install.sh does with libraries that are already on the computer. Nothing is really installed: the package manager,
# sudo and the download are stand-ins in a folder of their own.
#
#   bash tests/install.sh
set -uo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
bad=0
ok() { if [[ $2 == *"$3"* ]]; then echo "ok   $1"; else echo "FAIL $1: no \"$3\" in: $2"; bad=$((bad + 1)); fi; }

mkdir -p "$T/tools" "$T/release" "$T/bar/lib/ostrobar" "$T/bar/bin"
for one in bash env awk sed grep sort head tail cat cp rm mkdir id uname getconf ldd tar gzip curl sha256sum paste dirname printf date; do
    ln -s "$(type -P "$one")" "$T/tools/$one"
done
cp "$(type -P true)" "$T/bar/lib/ostrobar/ostrobar"
tar -czf "$T/release/ostrobar-x86_64.tar.gz" -C "$T/bar" .
(cd "$T/release" && sha256sum ostrobar-x86_64.tar.gz >ostrobar-x86_64.tar.gz.sha256)
cp "$repo/install.sh" "$T/install.sh"

program() { mkdir -p "$T/$1"; printf '#!/usr/bin/env bash\n%s\n' "$3" >"$T/$1/$2"; chmod +x "$T/$1/$2"; }
# A stand-in for sudo. It writes down what it is asked to do, and copies files in the test's own folder without being root.
for system in apt arch void; do
    program $system sudo 'case $1 in rm|mkdir|cp) exec "$@" ;; *) echo "$*" >>"$T/asked"; exec "$@" ;; esac'
    program $system fc-list 'echo "Hurmit Nerd Font"'
done
# $T/here lists the packages that are installed, and $T/there those that can be installed, each as "name version".
program apt apt-get 'if [ "$1" = install ]; then shift; for one; do sed -i "/^$one /d" "$T/here"; grep "^$one " "$T/there" >>"$T/here"; done; fi'
program apt dpkg-query 'awk -v n="${!#}" "\$1 == n {print \"installed\", \$2}" "$T/here"'
program apt apt-cache 'awk -v n="$2" -v word="$([ "${LC_ALL:-}" = C ] && echo Candidate: || echo Kandidat:)" "\$1 == n {print \"  \" word, \$2}" "$T/there"'
program arch pacman 'case $1 in -Q) grep "^$2 " "$T/here" ;; -Si) awk -v n="$2" "\$1 == n {print \"Version :\", \$2}" "$T/there" ;; esac'

# Void's package manager reports success even when the user said no.
program void xbps-query 'file=$T/here; [ "$1" != -R ] || { file=$T/there; shift; }; awk -v n="$3" "\$1 == n {print n \"-\" \$2}" "$file"'
program void xbps-install 'echo "Aborting!"; exit 0'

# try SYSTEM ANSWER: runs install.sh and answers its question. It has a terminal unless ANSWER is "nobody".
try() {
    rm -rf "$T/usr" "$T/asked"; : >"$T/asked"
    local run="env -i T=$T HOME=$T/home PATH=$T/$1:$T/tools PREFIX=$T/usr OSTROBAR_RELEASE=file://$T/release bash $T/install.sh --no-setup"
    if [ "$2" = nobody ]; then said=$($run 2>&1 </dev/null); else said=$(printf '%s\n' "$2" | script -qec "$run" /dev/null 2>&1); fi
    said=${said//$'\r'/}
    is_there=$([ -e "$T/usr/lib/ostrobar/ostrobar" ] && echo yes || echo no)
}
others=$'libgtk4-layer-shell0 1.0\nlibnotify-bin 1\nlibsecret-tools 1\nwl-clipboard 2\nxdg-utils 1'

echo "== GTK is there, but too old"
printf '%s\n' "libgtk-4-1 4.14.5+ds-1" "$others" >"$T/here"; printf '%s\n' "libgtk-4-1 4.20.1+ds-1" "$others" >"$T/there"
cp "$T/here" "$T/before"
try apt n
ok "it says which is there and which comes" "$said" "Update libgtk-4-1 from 4.14.5+ds-1 to 4.20.1+ds-1?"
ok "no: nothing's changed" "$said, $is_there, $(cat "$T/asked"), $(cmp "$T/here" "$T/before" && echo same)" "Nothing was changed., no, , same"
try apt ""
ok "Enter is no" "$is_there, $(cmp "$T/here" "$T/before" && echo same)" "no, same"
try apt nobody
ok "nobody to ask is no" "$is_there, $(cmp "$T/here" "$T/before" && echo same)" "no, same"
try apt y
ok "yes: only that one, and then the bar" "$is_there, $(cat "$T/asked")." "yes, apt-get install libgtk-4-1."

echo "== the system has no newer one"
cp "$T/before" "$T/here"; cp "$T/before" "$T/there"
try apt y
ok "it says so, and changes nothing" "$said, $is_there, $(cat "$T/asked")." "Nothing was changed., no, ."

echo "== everything's there"
printf '%s\n' "libgtk-4-1 4.18.6+ds-2" "$others" >"$T/here"; printf '%s\n' "libgtk-4-1 4.20.1+ds-1" "$others" >"$T/there"
try apt nobody
ok "nothing's installed or updated but the bar" "$is_there, $(cat "$T/asked")." "yes, ."
sed -i '/^wl-clipboard/d' "$T/here"
try apt nobody
ok "one is missing, and nobody to ask: nothing" "$is_there, $(cat "$T/asked")." "no, ."
try apt y
ok "one is missing: only that one" "$is_there, $(cat "$T/asked")." "yes, apt-get install wl-clipboard."

program apt Hyprland 'echo "Hyprland 0.53.3 built from branch v0.53.3"'
try apt nobody
ok "too old a Hyprland is said, and the bar's installed" "$is_there, $said" "0.53.3 is installed. Update it before you start the bar."; ok "and the bar's there" "$is_there" yes
program apt Hyprland 'echo "Hyprland 0.57.2 built from branch v0.57.2"'
try apt nobody
ok "a new enough one isn't" "$is_there $(grep -c 'needs Hyprland' <<<"$said")" "yes 0"
rm "$T/apt/Hyprland"

echo "== the bar is there as a package"
echo "ostrobar 0.1.0" >>"$T/here"
try apt n
ok "no second one" "$said, $is_there" "Nothing was changed., no"

echo "== Arch, with an old GTK"
printf 'gtk4 1:4.14.5-1\ngtk4-layer-shell 1.0-1\nlibnotify 1-1\nlibsecret 1-1\nwl-clipboard 2-1\nxdg-utils 1-1\n' >"$T/here"
sed 's/4.14.5/4.20.1/' "$T/here" >"$T/there"
try arch y
ok "never only a part of the system" "$said, $is_there, $(cat "$T/asked")." "sudo pacman -Syu, and then run this again. Nothing was changed., no, ."

echo "== Void, where no isn't an error"
printf 'gtk4 4.20.1_1\ngtk4-layer-shell 1.0_1\nlibnotify 1_1\nlibsecret 1_1\nwl-clipboard 2_1\nxdg-utils 1_1\n' >"$T/there"
sed '/^wl-/d' "$T/there" >"$T/here"
try void n
ok "no is no" "$said, $is_there" "wl-clipboard wasn't installed, and the bar needs it. The bar wasn't installed., no"

echo "== the download"
cp "$T/there" "$T/here"
mv "$T/release" "$T/away"; mkdir "$T/release"
try void nobody
ok "it can't be downloaded: it says so, and doesn't build" "$said, $is_there" "couldn't be downloaded. Nothing was installed. Try again later., no"
cp "$T/away/"* "$T/release/"; echo x >>"$T/release/ostrobar-x86_64.tar.gz"
try void nobody
ok "damaged" "$said, $is_there" "Nothing was installed. Try again later., no"
rm -rf "$T/release"; mv "$T/away" "$T/release"
umask 077
try void nobody
ok "everybody can read it, whatever the umask" "$(stat -c %a "$T/usr/lib/ostrobar")" "755"

echo "$bad failed"
[ "$bad" = 0 ]
