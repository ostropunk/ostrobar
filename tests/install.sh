#!/usr/bin/env bash
# Tests what install.sh does with libraries that are already on the computer. Nothing is really installed: the package manager,
# sudo and the download are stand-ins in a folder of their own.
#
#   bash tests/install.sh
set -uo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
failed_count=0
expect_contains() { if [[ $2 == *"$3"* ]]; then echo "ok   $1"; else echo "FAIL $1: no \"$3\" in: $2"; failed_count=$((failed_count + 1)); fi; }

mkdir -p "$T/tools" "$T/release" "$T/bar/lib/ostrobar" "$T/bar/bin"
for tool in bash env awk sed grep sort head tail cat cp rm mkdir id uname getconf ldd tar gzip curl sha256sum paste dirname printf date; do
    ln -s "$(type -P "$tool")" "$T/tools/$tool"
done
cp "$(type -P true)" "$T/bar/lib/ostrobar/ostrobar"
tar -czf "$T/release/ostrobar-x86_64.tar.gz" -C "$T/bar" .
(cd "$T/release" && sha256sum ostrobar-x86_64.tar.gz >ostrobar-x86_64.tar.gz.sha256)
cp "$repo/install.sh" "$T/install.sh"

make_stand_in() { mkdir -p "$T/$1"; printf '#!/usr/bin/env bash\n%s\n' "$3" >"$T/$1/$2"; chmod +x "$T/$1/$2"; }
# A stand-in for sudo. It writes down what it is asked to do, and copies files in the test's own folder without being root.
for system in apt arch void; do
    make_stand_in $system sudo 'case $1 in rm|mkdir|cp) exec "$@" ;; *) echo "$*" >>"$T/asked"; exec "$@" ;; esac'
    make_stand_in $system fc-list 'echo "Hurmit Nerd Font"'
done
# $T/here lists the packages that are installed, and $T/there those that can be installed, each as "name version".
make_stand_in apt apt-get 'if [ "$1" = install ]; then shift; for one; do sed -i "/^$one /d" "$T/here"; grep "^$one " "$T/there" >>"$T/here"; done; fi'
make_stand_in apt dpkg-query 'awk -v n="${!#}" "\$1 == n {print \"installed\", \$2}" "$T/here"'
make_stand_in apt apt-cache 'awk -v n="$2" -v word="$([ "${LC_ALL:-}" = C ] && echo Candidate: || echo Kandidat:)" "\$1 == n {print \"  \" word, \$2}" "$T/there"'
make_stand_in arch pacman 'case $1 in -Q) grep "^$2 " "$T/here" ;; -Si) awk -v n="$2" "\$1 == n {print \"Version :\", \$2}" "$T/there" ;; esac'

# Void's package manager reports success even when the user said no.
make_stand_in void xbps-query 'file=$T/here; [ "$1" != -R ] || { file=$T/there; shift; }; awk -v n="$3" "\$1 == n {print n \"-\" \$2}" "$file"'
make_stand_in void xbps-install 'echo "Aborting!"; exit 0'

# run_install SYSTEM ANSWER: runs install.sh and answers its question. It has a terminal unless ANSWER is "nobody".
run_install() {
    rm -rf "$T/usr" "$T/asked"; : >"$T/asked"
    local run="env -i T=$T HOME=$T/home PATH=$T/$1:$T/tools PREFIX=$T/usr OSTROBAR_RELEASE=file://$T/release bash $T/install.sh --no-setup"
    if [ "$2" = nobody ]; then output=$($run 2>&1 </dev/null); else output=$(printf '%s\n' "$2" | script -qec "$run" /dev/null 2>&1); fi
    output=${output//$'\r'/}
    is_there=$([ -e "$T/usr/lib/ostrobar/ostrobar" ] && echo yes || echo no)
}
other_packages=$'libgtk4-layer-shell0 1.0\nlibnotify-bin 1\nlibsecret-tools 1\nwl-clipboard 2\nxdg-utils 1'

echo "== GTK is there, but too old"
printf '%s\n' "libgtk-4-1 4.14.5+ds-1" "$other_packages" >"$T/here"; printf '%s\n' "libgtk-4-1 4.20.1+ds-1" "$other_packages" >"$T/there"
cp "$T/here" "$T/before"
run_install apt n
expect_contains "it says which is there and which comes" "$output" "Update libgtk-4-1 from 4.14.5+ds-1 to 4.20.1+ds-1?"
expect_contains "no: nothing's changed" "$output, $is_there, $(cat "$T/asked"), $(cmp "$T/here" "$T/before" && echo same)" "Nothing was changed., no, , same"
run_install apt ""
expect_contains "Enter is no" "$is_there, $(cmp "$T/here" "$T/before" && echo same)" "no, same"
run_install apt nobody
expect_contains "nobody to ask is no" "$is_there, $(cmp "$T/here" "$T/before" && echo same)" "no, same"
run_install apt y
expect_contains "yes: only that one, and then the bar" "$is_there, $(cat "$T/asked")." "yes, apt-get install libgtk-4-1."

echo "== the system has no newer one"
cp "$T/before" "$T/here"; cp "$T/before" "$T/there"
run_install apt y
expect_contains "it says so, and changes nothing" "$output, $is_there, $(cat "$T/asked")." "Nothing was changed., no, ."

echo "== everything's there"
printf '%s\n' "libgtk-4-1 4.18.6+ds-2" "$other_packages" >"$T/here"; printf '%s\n' "libgtk-4-1 4.20.1+ds-1" "$other_packages" >"$T/there"
run_install apt nobody
expect_contains "nothing's installed or updated but the bar" "$is_there, $(cat "$T/asked")." "yes, ."
sed -i '/^wl-clipboard/d' "$T/here"
run_install apt nobody
expect_contains "one is missing, and nobody to ask: nothing" "$is_there, $(cat "$T/asked")." "no, ."
run_install apt y
expect_contains "one is missing: only that one" "$is_there, $(cat "$T/asked")." "yes, apt-get install wl-clipboard."

make_stand_in apt Hyprland 'echo "Hyprland 0.53.3 built from branch v0.53.3"'
run_install apt nobody
expect_contains "too old a Hyprland is said, and the bar's installed" "$is_there, $output" "0.53.3 is installed. Update it before you start the bar."; expect_contains "and the bar's there" "$is_there" yes
make_stand_in apt Hyprland 'echo "Hyprland 0.57.2 built from branch v0.57.2"'
run_install apt nobody
expect_contains "a new enough one isn't" "$is_there $(grep -c 'needs Hyprland' <<<"$output")" "yes 0"
rm "$T/apt/Hyprland"

echo "== the bar is there as a package"
echo "ostrobar 0.1.0" >>"$T/here"
run_install apt n
expect_contains "no second one" "$output, $is_there" "Nothing was changed., no"

echo "== Arch, with an old GTK"
printf 'gtk4 1:4.14.5-1\ngtk4-layer-shell 1.0-1\nlibnotify 1-1\nlibsecret 1-1\nwl-clipboard 2-1\nxdg-utils 1-1\n' >"$T/here"
sed 's/4.14.5/4.20.1/' "$T/here" >"$T/there"
run_install arch y
expect_contains "never only a part of the system" "$output, $is_there, $(cat "$T/asked")." "sudo pacman -Syu, and then run this again. Nothing was changed., no, ."

echo "== Void, where no isn't an error"
printf 'gtk4 4.20.1_1\ngtk4-layer-shell 1.0_1\nlibnotify 1_1\nlibsecret 1_1\nwl-clipboard 2_1\nxdg-utils 1_1\n' >"$T/there"
sed '/^wl-/d' "$T/there" >"$T/here"
run_install void n
expect_contains "no is no" "$output, $is_there" "wl-clipboard wasn't installed, and the bar needs it. The bar wasn't installed., no"

echo "== the download"
cp "$T/there" "$T/here"
mv "$T/release" "$T/away"; mkdir "$T/release"
run_install void nobody
expect_contains "it can't be downloaded: it says so, and doesn't build" "$output, $is_there" "couldn't be downloaded. Nothing was installed. Try again later., no"
cp "$T/away/"* "$T/release/"; echo x >>"$T/release/ostrobar-x86_64.tar.gz"
run_install void nobody
expect_contains "damaged" "$output, $is_there" "Nothing was installed. Try again later., no"
rm -rf "$T/release"; mv "$T/away" "$T/release"
umask 077
run_install void nobody
expect_contains "everybody can read it, whatever the umask" "$(stat -c %a "$T/usr/lib/ostrobar")" "755"

echo "$failed_count failed"
[ "$failed_count" = 0 ]
