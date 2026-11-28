#!/usr/bin/env bash
# Arch Linux with ostrobar on an Intel Mac with Apple's T2 chip, made for the MacBook Air (Retina, 13",
# 2018 = MacBookAir8,1; 2019 = 8,2). It ERASES THE WHOLE INTERNAL SSD (macOS too) and installs Arch with
# t2linux's kernel, Hyprland and a copy of this ostrobar folder; at your first login on the text console
# ostrobar's own installer (install.sh) starts.
#
# Run it as root from t2linux's Arch ISO (https://github.com/t2linux/archiso-t2/releases/latest), with
# the internet up, from the ostrobar folder:
#     bash hardware/macbook-t2/install-arch.sh              asks everything, then asks once more before erasing
#     bash hardware/macbook-t2/install-arch.sh --dry-run    asks the same, shows what it would do, changes nothing
#     … --disk /dev/nvme0n1                                 another disk (the default is the Mac's SSD)
# The whole way, step by step (macOS first, for the Wi-Fi firmware): docs/how-to/install-on-a-t2-mac.md
#
# What it sets up, each because the T2 Macs need it (https://wiki.t2linux.org):
#   - the linux-t2 kernel from the arch-mact2 repository: keyboard, trackpad, audio and the fans go through
#     the T2 (its t2bce modules, loaded early so the keyboard works before the system is up)
#   - Apple's Wi-Fi/Bluetooth firmware: not free to share, so it's taken from what the live system loaded
#     (firmware.sh -i get_from_efi) and the copy macOS put on the EFI partition is kept on the new one
#   - systemd-boot, installed without writing EFI variables (the T2 Macs don't take that well); the Mac
#     starts \EFI\BOOT\BOOTX64.EFI by itself
#   - NetworkManager with iwd for Wi-Fi (wpa_supplicant ≥ 2.11 breaks Broadcom Wi-Fi), the Wi-Fi network
#     you used here carried over; the T2's own network link to the Mac left alone
#   - kernel options intel_iommu=on iommu=pt pm_async=off; t2fanrd for the fans; zram for swap
set -euo pipefail

DISK=/dev/nvme0n1
DRY=0
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) DRY=1 ;;
        --disk) DISK="${2:?--disk needs a device, like /dev/nvme0n1}"; shift ;;
        -h|--help) sed -n '2,25p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "Unknown option: $1 (try --help)"; exit 2 ;;
    esac
    shift
done

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
OSTROBAR="$(cd "$HERE/../.." && pwd)"
MNT=/mnt
FW=/tmp/t2-firmware          # the EFI partition's firmware copy, kept here while the disk is erased
T2_REPO='https://mirror.funami.tech/arch-mact2/os/x86_64'
# t2linux's network link between the Mac and its T2 chip: not a network for NetworkManager
T2_NCM_MAC='ac:de:48:00:11:22'

B=$'\e[1m'; N=$'\e[0m'
heading() { printf '\n%s── %s ──%s\n' "$B" "$1" "$N"; }
die() { echo "$*" >&2; exit 1; }
# run command …: shows it, runs it unless this is a dry run
run() { echo "  \$ $*"; [ "$DRY" = 1 ] || "$@"; }
# ask "question" default → the answer on stdout (Enter takes the default)
ask() { local a; read -r -p "$1 [$2]: " a || exit 1; echo "${a:-$2}"; }
yes_no() { local a; read -r -p "$1 [y/N]: " a || exit 1; [[ "$a" =~ ^[YyJj] ]]; }
# the disk's partitions: nvme0n1 → nvme0n1p1, sda → sda1
part() { if [[ "$DISK" =~ [0-9]$ ]]; then echo "${DISK}p$1"; else echo "${DISK}$1"; fi; }

# ───────────────────────── 1. checks ─────────────────────────
heading "Checks"
[ "$(id -u)" = 0 ] || die "Run this as root (the live system logs you in as root)."
[ -d /sys/firmware/efi ] || die "This system didn't start in UEFI mode; start the USB stick from the Mac's boot picker (hold Option ⌥)."
have() { command -v "$1" >/dev/null 2>&1; }
for p in pacstrap arch-chroot genfstab sgdisk mkfs.fat mkfs.ext4 curl; do
    have "$p" || die "$p is missing: this is meant for t2linux's Arch ISO."
done
[ -b "$DISK" ] || die "$DISK isn't a disk here (lsblk shows them; --disk chooses another)."
[ -f "$OSTROBAR/install.sh" ] || die "Can't find ostrobar's installer (install.sh) around $HERE: run this from inside the ostrobar folder."

model="$(cat /sys/class/dmi/id/product_name 2>/dev/null || echo unknown)"
case "$model" in
    MacBookAir8,1|MacBookAir8,2) echo "This Mac: $model (MacBook Air with T2): good." ;;
    MacBook*|iMac*|Macmini*|MacPro*) echo "This Mac: $model. Made for the MacBook Air 2018/2019, but the other T2 Macs need the same."
                                      yes_no "Carry on?" || exit 1 ;;
    *) echo "This isn't a Mac ($model). The T2 parts won't do anything here (fine for trying this in a VM)."
       yes_no "Carry on?" || exit 1 ;;
esac

if curl -fsS -m 10 -o /dev/null https://archlinux.org; then
    echo "The internet: up."
else
    die "No internet. Wi-Fi: load the firmware first (bash /path/to/firmware.sh -i get_from_efi), then iwctl:
  station wlan0 scan; station wlan0 get-networks; station wlan0 connect \"<network>\"
Or a USB-C Ethernet adapter, or a phone's USB tethering. The how-to explains it."
fi

# Apple's Wi-Fi firmware the live system has: what no package owns in /usr/lib/firmware/brcm
apple_fw=()
while IFS= read -r f; do
    pacman -Qoq "$f" >/dev/null 2>&1 || apple_fw+=("$f")
done < <(find /usr/lib/firmware/brcm -maxdepth 1 \( -type f -o -type l \) 2>/dev/null | sort)
if [ "${#apple_fw[@]}" -gt 0 ]; then
    echo "Apple's Wi-Fi firmware: loaded here (${#apple_fw[@]} file(s) no package owns); it comes along."
else
    echo "Apple's Wi-Fi firmware: not loaded here, so the new system has no Wi-Fi until you add it"
    echo "(get-apple-firmware, then its option 3: downloads it from Apple; needs the internet another way)."
    yes_no "Carry on without it?" || exit 1
fi

# ───────────────────────── 2. questions ─────────────────────────
heading "Your system"
echo "Enter takes the suggestion in brackets."
host="$(ask "This computer's name" macbook)"
[[ "$host" =~ ^[a-zA-Z0-9-]{1,63}$ ]] || die "A computer's name: letters, digits and - only."
while true; do
    user="$(ask "Your user name (small letters)" "")"
    [[ "$user" =~ ^[a-z_][a-z0-9_-]{0,31}$ ]] && [ "$user" != root ] && break
    echo "  Small letters, digits, _ and -, starting with a letter."
done
while true; do
    read -r -s -p "Your password (for logging in and sudo; root gets none): " pw1 || exit 1; echo
    read -r -s -p "The same again: " pw2 || exit 1; echo
    [ -n "$pw1" ] && [ "$pw1" = "$pw2" ] && break
    echo "  They didn't match (or it was empty); again."
done
tz="$(ask "Time zone (as in /usr/share/zoneinfo)" Europe/Stockholm)"
[ -f "/usr/share/zoneinfo/$tz" ] || die "No time zone $tz (try e.g. Europe/Stockholm)."
lang="$(ask "Language of the system (locale)" sv_SE.UTF-8)"
grep -q "^#\?${lang//./\\.} " /etc/locale.gen || die "No locale $lang in /etc/locale.gen."
keymap="$(ask "Keyboard on the text console" sv-latin1)"
localectl list-keymaps 2>/dev/null | grep -qx "$keymap" || die "No console keymap $keymap (localectl list-keymaps)."
crypt=0
yes_no "Encrypt the disk (a passphrase at every start; the keyboard works for it)?" && crypt=1
a11y=0
if systemctl is-active -q espeakup 2>/dev/null; then
    echo "The screen reader (espeakup) is on here; it stays on in the new system's text console."
    a11y=1
fi

heading "Erasing $DISK"
lsblk -o NAME,SIZE,FSTYPE,LABEL "$DISK"
echo
echo "${B}Everything on $DISK goes: macOS, its recovery and all files.${N} (Apple's Internet Recovery,"
echo "⌥⌘R at start, can put macOS back later.)"
read -r -p "Type ERASE to go on: " ok || exit 1
[ "$ok" = ERASE ] || die "Not erased; nothing changed."

# ───────────────────────── 3. the firmware macOS left on the EFI partition ─────────────────────────
heading "Keeping the firmware copy"
run mkdir -p "$FW"
efi_old="$(part 1)"
if [ "$(blkid -s TYPE -o value "$efi_old" 2>/dev/null)" = vfat ]; then
    tmp="$(mktemp -d)"
    if mount -t vfat -o ro "$efi_old" "$tmp" 2>/dev/null; then
        for f in firmware-raw.tar.gz firmware.sh; do
            [ -f "$tmp/$f" ] && run cp "$tmp/$f" "$FW/"
        done
        umount "$tmp"
    fi
    rmdir "$tmp"
fi
ls "$FW"/firmware-raw.tar.gz >/dev/null 2>&1 && echo "Kept: the EFI partition's firmware copy (it goes on the new one)." \
                                           || echo "No firmware copy on the EFI partition (fine if Wi-Fi works anyway)."

# ───────────────────────── 4. the disk ─────────────────────────
heading "Partitions"
umount -R "$MNT" 2>/dev/null || true
cryptsetup close root 2>/dev/null || true
run sgdisk --zap-all "$DISK"
# 1 GiB EFI partition (the kernels live there), the rest for the system
run sgdisk -n1:0:+1G -t1:ef00 -c1:EFI -n2:0:0 -t2:"$([ "$crypt" = 1 ] && echo 8309 || echo 8304)" -c2:arch "$DISK"
run partprobe "$DISK" || true
[ "$DRY" = 1 ] || udevadm settle
EFI="$(part 1)"; ROOTP="$(part 2)"
run mkfs.fat -F 32 -n EFI "$EFI"
ROOTDEV="$ROOTP"
if [ "$crypt" = 1 ]; then
    echo "The passphrase for the disk (asked at every start):"
    run cryptsetup luksFormat --type luks2 --batch-mode --verify-passphrase "$ROOTP"
    run cryptsetup open "$ROOTP" root
    ROOTDEV=/dev/mapper/root
fi
run mkfs.ext4 -F -L arch "$ROOTDEV"
run mount "$ROOTDEV" "$MNT"
run mount --mkdir -o fmask=0077,dmask=0077 "$EFI" "$MNT/boot"
for f in "$FW"/*; do [ -f "$f" ] && run cp "$f" "$MNT/boot/"; done

# ───────────────────────── 5. the packages ─────────────────────────
heading "Installing Arch (some minutes)"
# the live system gets the arch-mact2 repository (t2linux's ISO usually has it already); pacstrap
# installs with the live system's pacman.conf
if ! grep -q '^\[arch-mact2\]' /etc/pacman.conf; then
    [ "$DRY" = 1 ] || printf '\n[arch-mact2]\nServer = %s\nSigLevel = Never\n' "$T2_REPO" >>/etc/pacman.conf
    echo "  (arch-mact2 added to the live system's /etc/pacman.conf)"
fi
pkgs=(
    base base-devel linux-firmware intel-ucode
    # t2linux: the kernel, its mirror list, the audio profiles, the fans, Apple's firmware fetcher
    linux-t2 linux-t2-headers arch-mact2-mirrorlist apple-t2-audio-config t2fanrd apple-bcm-firmware-fetcher
    # the network: NetworkManager (ostrobar's network pill uses it) with iwd for Wi-Fi
    networkmanager iwd
    # Intel UHD 617: Mesa's drivers, video decoding; sound with PipeWire
    mesa vulkan-intel intel-media-driver pipewire pipewire-pulse pipewire-alsa wireplumber
    # what ostrobar's installer starts from (it offers the rest): Hyprland, a terminal, git, Python;
    # the GitHub CLI for signing in while ostrobar's repository is private
    hyprland kitty git python github-cli
    sudo nano man-db bash-completion zram-generator
)
[ "$crypt" = 1 ] && pkgs+=(cryptsetup)
[ "$a11y" = 1 ] && pkgs+=(espeakup)
run pacman -Sy --noconfirm archlinux-keyring
run pacstrap -K "$MNT" "${pkgs[@]}"

# Apple's Wi-Fi firmware, as the live system has it
if [ "${#apple_fw[@]}" -gt 0 ]; then
    run mkdir -p "$MNT/usr/lib/firmware/brcm"
    run cp -a "${apple_fw[@]}" "$MNT/usr/lib/firmware/brcm/"
fi

[ "$DRY" = 1 ] || genfstab -U "$MNT" >>"$MNT/etc/fstab"
echo "  \$ genfstab -U $MNT >> $MNT/etc/fstab"

# ───────────────────────── 6. the system's settings ─────────────────────────
heading "Settings"
# put path text: writes a file in the new system (dry run: only says so)
put() {
    echo "  → $1"
    [ "$DRY" = 1 ] && return 0
    mkdir -p "$(dirname "$MNT$1")"
    printf '%s\n' "$2" >"$MNT$1"
}

# the new system's pacman.conf: the arch-mact2 repository through its mirror list
[ "$DRY" = 1 ] || grep -q '^\[arch-mact2\]' "$MNT/etc/pacman.conf" || \
    printf '\n[arch-mact2]\nInclude = /etc/pacman.d/arch-mact2-mirrorlist\nSigLevel = Never\n' >>"$MNT/etc/pacman.conf"

put /etc/hostname "$host"
put /etc/hosts "127.0.0.1 localhost
::1       localhost
127.0.1.1 $host"
put /etc/locale.conf "LANG=$lang"
# locale.gen: the chosen language and en_US (some programs expect it), as the live system's lines say them
gen="$(grep -m1 "^#\?${lang//./\\.} " /etc/locale.gen | sed 's/^#//')"
[ "$lang" = en_US.UTF-8 ] || gen="$gen
en_US.UTF-8 UTF-8"
echo "  → /etc/locale.gen: ${gen//$'\n'/, }"
[ "$DRY" = 1 ] || printf '%s\n' "$gen" >>"$MNT/etc/locale.gen"
put /etc/vconsole.conf "KEYMAP=$keymap"

# the T2's modules early (the keyboard for the disk passphrase), and always
hooks='base systemd autodetect microcode modconf kms keyboard sd-vconsole block filesystems fsck'
[ "$crypt" = 1 ] && hooks='base systemd autodetect microcode modconf kms keyboard sd-vconsole block sd-encrypt filesystems fsck'
put /etc/mkinitcpio.conf.d/t2.conf "# T2 Macs (hardware/macbook-t2/install-arch.sh): the keyboard and trackpad go through the T2
MODULES=(t2bce_dma t2bce_core t2bce_vhci)
HOOKS=($hooks)"
put /etc/modules-load.d/t2.conf "t2bce_vhci"

put /etc/NetworkManager/conf.d/wifi-backend.conf "# wpa_supplicant 2.11+ breaks Broadcom Wi-Fi on the T2 Macs; iwd works
[device]
wifi.backend=iwd"
put /etc/NetworkManager/conf.d/t2-ncm.conf "# the T2 chip's own network link to the Mac: not a network
[keyfile]
unmanaged-devices=mac:$T2_NCM_MAC"
put /etc/systemd/zram-generator.conf "[zram0]
zram-size = ram / 2"
put /etc/sudoers.d/10-wheel "%wheel ALL=(ALL:ALL) ALL"

# the Wi-Fi networks iwctl knew here, for NetworkManager (plain names with a passphrase)
for psk in /var/lib/iwd/*.psk; do
    [ -f "$psk" ] || continue
    ssid="$(basename "$psk" .psk)"
    [[ "$ssid" == =* ]] && continue     # a name iwd stores in hex: left out, connect again there
    pass="$(sed -n 's/^Passphrase=//p' "$psk" | head -1)"
    [ -n "$pass" ] || continue
    f="/etc/NetworkManager/system-connections/$ssid.nmconnection"
    put "$f" "[connection]
id=$ssid
uuid=$(cat /proc/sys/kernel/random/uuid)
type=wifi

[wifi]
mode=infrastructure
ssid=$ssid

[wifi-security]
key-mgmt=wpa-psk
psk=$pass

[ipv4]
method=auto

[ipv6]
method=auto"
    [ "$DRY" = 1 ] || chmod 600 "$MNT$f"
    echo "    (Wi-Fi \"$ssid\" carried over)"
done

# ───────────────────────── 7. inside the new system ─────────────────────────
heading "Boot loader, user, services"
ROOT_UUID="$(blkid -s UUID -o value "$ROOTP" 2>/dev/null || echo DRY-RUN)"
if [ "$crypt" = 1 ]; then
    root_opts="rd.luks.name=$ROOT_UUID=root root=/dev/mapper/root"
else
    root_opts="root=UUID=$ROOT_UUID"
fi
opts="$root_opts rw intel_iommu=on iommu=pt pm_async=off quiet"
put /boot/loader/loader.conf "default arch.conf
timeout 3
editor no"
put /boot/loader/entries/arch.conf "title   Arch Linux (T2)
linux   /vmlinuz-linux-t2
initrd  /initramfs-linux-t2.img
options $opts"

services="NetworkManager t2fanrd systemd-timesyncd fstrim.timer systemd-boot-update"
[ "$a11y" = 1 ] && services="$services espeakup"
chroot_script="set -e
ln -sf /usr/share/zoneinfo/$tz /etc/localtime
hwclock --systohc
locale-gen
mkinitcpio -P
# no EFI variables: the T2 Macs don't take writing them well; the Mac starts \\EFI\\BOOT\\BOOTX64.EFI
bootctl install --esp-path=/boot --no-variables
useradd -m -G wheel -s /bin/bash $user
passwd -l root
systemctl enable $services"
echo "$chroot_script" | sed 's/^/  (chroot) /'
if [ "$DRY" = 0 ]; then
    arch-chroot "$MNT" bash -c "$chroot_script"
    printf '%s:%s\n' "$user" "$pw1" | arch-chroot "$MNT" chpasswd
fi
unset pw1 pw2

# ───────────────────────── 8. ostrobar ─────────────────────────
# Not ostrobar itself: its one-file installer, and a first-login script that runs it as you (never as
# root). At your first login on the text console: the network (the Wi-Fi menu if there's none), GitHub
# (a sign-in with a code, while ostrobar's repository is private), then install.sh downloads ostrobar
# into ~/.config/quickshell/ostrobar and goes on as on any Linux.
heading "ostrobar"
home="/home/$user"
repo="https://github.com/ostropunk/ostrobar.git"
branch="$(cat "$HERE/ostrobar-branch" 2>/dev/null || echo main)"
echo "  → $home/.ostrobar-install.sh: ostrobar's installer; at your first login it downloads ostrobar ($branch)"
first_login='#!/bin/bash
# ostrobar, at the first login after hardware/macbook-t2/install-arch.sh (again any time: bash ~/.ostrobar-first-login.sh):
# the network, GitHub while the repository is private, then ostrobar'"'"'s installer, as you
REPO="'"$repo"'"
BRANCH="'"$branch"'"
online() { curl -fsS -m 6 -o /dev/null https://github.com; }
echo "Welcome. Setting up ostrobar."
until online; do
    echo "No internet yet: choose your Wi-Fi network in the menu that opens (Esc leaves it)."
    sleep 2; nmtui-connect || true
    online && break
    read -r -p "Still no internet. Enter tries again, s skips for now: " a
    [ "$a" = s ] && { echo "Later: bash ~/.ostrobar-first-login.sh"; exit 0; }
done
if ! GIT_TERMINAL_PROMPT=0 git ls-remote "$REPO" >/dev/null 2>&1; then
    echo
    echo "ostrobar'"'"'s repository is private: sign in to GitHub. A code appears below: type it at"
    echo "github.com/login/device on your phone or another computer, then come back here."
    gh auth login --hostname github.com --git-protocol https --web </dev/tty \
        && gh auth setup-git \
        || { echo "Not signed in. Later: bash ~/.ostrobar-first-login.sh"; exit 0; }
fi
OSTROBAR_REPO="$REPO" OSTROBAR_BRANCH="$BRANCH" bash ~/.ostrobar-install.sh </dev/tty \
    && rm -f ~/.ostrobar-first-login.sh ~/.ostrobar-install.sh'
profile_hook='
# ostrobar, once: the first login on the text console sets it up (hardware/macbook-t2/install-arch.sh)
if [ -f ~/.ostrobar-first-login.sh ] && [ "$(tty)" = /dev/tty1 ]; then
    bash ~/.ostrobar-first-login.sh
fi'
echo "  → $home/.bash_profile: runs it at the first login"
if [ "$DRY" = 0 ]; then
    mkdir -p "$MNT$home"
    install -m 755 "$OSTROBAR/install.sh" "$MNT$home/.ostrobar-install.sh"
    printf '%s\n' "$first_login" >"$MNT$home/.ostrobar-first-login.sh"
    chmod 755 "$MNT$home/.ostrobar-first-login.sh"
    printf '%s\n' "$profile_hook" >>"$MNT$home/.bash_profile"
    arch-chroot "$MNT" chown -R "$user:$user" "$home"
fi

# ───────────────────────── done ─────────────────────────
heading "Done"
if [ "$DRY" = 1 ]; then
    echo "Dry run: nothing changed."
    exit 0
fi
sync
umount -R "$MNT"
[ "$crypt" = 1 ] && cryptsetup close root
cat <<EOF
Arch is installed. Next:
  1. reboot, and take the USB stick out when the screen goes dark
  2. log in as $user on the text console: it connects (the Wi-Fi from here, or a menu), signs in to GitHub
     while ostrobar's repository is private (a code for your phone), then ostrobar's installer downloads it
  3. then: start-hyprland  (or the login screen, if you let the installer set one up)
The Mac starts Arch by itself; holding Option ⌥ at start shows it as "EFI Boot".
EOF
