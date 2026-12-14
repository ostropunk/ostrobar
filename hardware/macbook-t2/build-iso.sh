#!/usr/bin/env bash
# Build the USB-stick image for installing Arch + ostrobar on a T2 Mac (MacBook Air 2018/2019):
# t2linux's Arch live system (github.com/t2linux/archiso-t2, GPL-3.0, fetched at build time at a pinned
# commit, not kept here) with the Mac part of ostrobar in /root/ostrobar: hardware/macbook-t2/ (the Mac's
# installer), ostrobar's one-file install.sh, the guide, the license. Not ostrobar itself: the new system
# downloads it at your first login (as you), from this branch. On the stick, after Wi-Fi:
#     bash /root/ostrobar/hardware/macbook-t2/install-arch.sh
# (docs/how-to/install-on-a-t2-mac.md).
#
#     hardware/macbook-t2/build-iso.sh [--prepare] [git ref]     default: HEAD, committed work only
#     --prepare: only the profile, in ~/iso/work/profile (no sudo, no image): to look it over
#
# Needs the archiso and grub packages (sudo pacman -S archiso grub) and asks for sudo for mkarchiso itself. Writes
# ~/iso/ostrobar-t2-<date>-<commit>.iso; its work folder (~/iso/work, a few GB) is removed afterwards.
#
# Two things never go on the image:
#   - Apple's Wi-Fi and Bluetooth firmware: it isn't ours to hand out. The live system fetches it from
#     macOS on the internal SSD (apple-bcm-firmware-fetcher), the installer keeps macOS's EFI copy.
#   - The image itself never goes into ostrobar's repository (it's big): it's published on its own.
set -euo pipefail

UPSTREAM=https://github.com/t2linux/archiso-t2.git
PIN=f20577d5a432616b15ee7acc9618ae3226719cb4        # archiso-t2 "senpai", 2026-09-16

die() { echo "build-iso.sh: $*" >&2; exit 1; }
here=$(dirname "$(readlink -f "$0")")
repo=$(git -C "$here" rev-parse --show-toplevel)
prepare=; [ "${1:-}" = --prepare ] && { prepare=1; shift; }
ref=${1:-HEAD}
commit=$(git -C "$repo" rev-parse --short "$ref^{commit}") || die "no commit \"$ref\""
out=$HOME/iso
work=$out/work
[ -n "$prepare" ] || command -v mkarchiso >/dev/null || die "mkarchiso is missing: sudo pacman -S archiso grub"
# (the profile boots the stick with GRUB: mkarchiso needs grub-install here)
[ -n "$prepare" ] || command -v grub-install >/dev/null || die "grub-install is missing: sudo pacman -S grub"
command -v git >/dev/null || die "git is missing"
[ "$(id -u)" != 0 ] || die "run it as yourself; it asks for sudo when it needs it"
git -C "$repo" diff --quiet "$ref" -- 2>/dev/null || echo "(uncommitted changes aren't on the image: it takes $ref, $commit)"

mkdir -p "$out"
# (a build's work folder is root's)
if [ -d "$work" ]; then rm -rf "$work" 2>/dev/null || sudo rm -rf "$work"; fi
mkdir -p "$work"

echo "── the profile: archiso-t2 at ${PIN:0:12}"
git clone --quiet "$UPSTREAM" "$work/archiso-t2"
git -C "$work/archiso-t2" -c advice.detachedHead=false checkout --quiet "$PIN"
profile=$work/profile
cp -a "$work/archiso-t2/archiso" "$profile"

# the branch the new system downloads ostrobar from: the one built here (pushed, so it's there)
branch=$(git -C "$repo" rev-parse --abbrev-ref "$ref")
[ "$branch" = HEAD ] && branch=main
# (a local branch pushed under another name, as dev → origin/main: the name on GitHub)
push=$(git -C "$repo" rev-parse --abbrev-ref "$branch@{push}" 2>/dev/null) || push=
case $push in origin/*) branch=${push#origin/} ;; esac
git -C "$repo" ls-remote --exit-code --heads origin "$branch" >/dev/null 2>&1 \
    || echo "(the branch \"$branch\" isn't on GitHub (yet): the new system can't download it until it is)"
echo "── the Mac part of ostrobar $commit into /root/ostrobar (it downloads \"$branch\" later)"
dest=$profile/airootfs/root/ostrobar
mkdir -p "$dest"
git -C "$repo" archive "$ref" install.sh LICENSE hardware/macbook-t2 docs/how-to/install-on-a-t2-mac.md | tar -x -C "$dest"
echo "$branch" > "$dest/hardware/macbook-t2/ostrobar-branch"
# mkarchiso copies airootfs without its modes: what's executable is listed for it (file_permissions)
perms=$(cd "$dest" && find . -type f -perm -u+x -printf '  ["/root/ostrobar/%P"]="0:0:755"\n')
cat >> "$profile/profiledef.sh" <<EOF

# ── ostrobar (hardware/macbook-t2/build-iso.sh) ──
iso_name="ostrobar-t2"
iso_version="\$(date --date="@\${SOURCE_DATE_EPOCH:-\$(date +%s)}" +%Y.%m.%d)-$commit"
file_permissions+=(
$perms
)
EOF
cat >> "$profile/airootfs/etc/motd" <<EOF

ostrobar's Mac installer ($commit) is on this stick. Once Wi-Fi works (iwctl), install Arch for ostrobar
(it ERASES the internal SSD; it asks first). ostrobar itself comes at your first login:
    bash /root/ostrobar/hardware/macbook-t2/install-arch.sh
EOF

[ -z "$prepare" ] || { echo "prepared: $profile"; exit 0; }
echo "── mkarchiso (sudo): about 10–20 minutes"
sudo mkarchiso -v -w "$work/build" -o "$out" "$profile"
iso=$(ls -t "$out"/ostrobar-t2-*.iso | head -1)
sudo chown "$(id -u):$(id -g)" "$iso"
sudo rm -rf "$work"
echo "done: $iso ($(du -h "$iso" | cut -f1))."
