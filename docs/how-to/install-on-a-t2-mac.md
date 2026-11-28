# Install Arch and ostrobar on a T2 Mac

> A side route, for one kind of machine. The normal way to install ostrobar is its own installer on a
> Linux you already have (`install.sh`, the main README). This page is only for putting Arch itself on
> an Intel Mac with Apple's T2 chip, where the Linux comes first.

From a Mac with macOS to Arch Linux with ostrobar, for the **MacBook Air (Retina, 13", 2018)**
(MacBookAir8,1; the 2019 one, 8,2, is the same). The other Intel Macs with Apple's T2 chip need the same
steps. The installer, `hardware/macbook-t2/install-arch.sh`, **erases the whole internal SSD**: macOS
goes. Apple's Internet Recovery (⌥⌘R at start) can put macOS back later.

Why a Mac needs more than a plain Arch install: the keyboard, the trackpad, the sound and the fans go
through the T2 chip, which only [t2linux](https://wiki.t2linux.org)'s kernel (`linux-t2`) drives; the
Wi-Fi needs Apple's firmware, which Apple doesn't let anyone share, so it's copied from your own macOS
first.

You need: a USB stick (USB-C, or with an adapter) and the internet. For the ostrobar folder, either a
second computer on the same network or a second USB stick.

## 1. In macOS: the Wi-Fi firmware

Open Terminal and run t2linux's firmware script:

```sh
curl -fsSLO https://wiki.t2linux.org/tools/firmware.sh
bash firmware.sh
```

Choose **1** (copy the firmware to the EFI partition). It puts the firmware and the script on the EFI
partition, where the live system and the installer find them.

## 2. In macOS Recovery: let the Mac start Linux

Turn the Mac off, then hold ⌘R while it starts. In **Utilities → Startup Security Utility**:

- Secure Boot: **No Security**
- Allowed Boot Media: **Allow booting from external or removable media**

## 3. The USB stick

Build the image on your Linux computer, from the ostrobar folder: t2linux's Arch live system with a copy
of this ostrobar on it (the committed work, at `/root/ostrobar`). It needs the archiso and grub packages and asks
for sudo; it takes 10–20 minutes and writes `~/iso/ostrobar-t2-<date>-<commit>.iso`:

```sh
sudo pacman -S archiso grub
hardware/macbook-t2/build-iso.sh
```

The image holds ostrobar's private code: keep it to yourself. Apple's Wi-Fi firmware is never on it (it
isn't ours to give); the live system fetches it from macOS (step 1). Write it to the stick (this erases
the stick), with the stick's device from `lsblk`:

```sh
sudo dd if=$HOME/iso/ostrobar-t2-*.iso of=/dev/sdX bs=4M status=progress oflag=sync
```

On macOS: `diskutil list`, `sudo diskutil unmountDisk /dev/diskX`, then
`sudo dd if=ostrobar-t2-*.iso of=/dev/rdiskX bs=1m`.

(t2linux's own image, <https://github.com/t2linux/archiso-t2/releases/latest>, works too: then the
ostrobar folder has to come over separately, as in the box under step 6.)

## 4. Start the live system

Plug in the stick, turn the Mac on holding **Option ⌥**, and choose the orange **EFI Boot** (if there
are two, try the right one first). A text console comes up, logged in as root.

The keyboard is American at first; for a Swedish one: `loadkeys sv-latin1`. For speech, start the
stick's speech boot entry instead, if it has one (Arch's own stick does) (it reads the console aloud; the installed system keeps it).

## 5. Wi-Fi in the live system

Load the firmware from step 1, then connect:

```sh
mount /dev/nvme0n1p1 /mnt
bash /mnt/firmware.sh        # choose 1 (from the EFI partition); keep the copy: y
umount /mnt
iwctl                        # then: station wlan0 scan
                             #       station wlan0 get-networks
                             #       station wlan0 connect "<network>"
                             #       exit
ping -c1 archlinux.org
```

The network you connect to here comes along: the installed system joins it by itself.

No Wi-Fi? A USB-C Ethernet adapter or a phone's USB tethering works too.

## 6. The installer

It's on the stick: `/root/ostrobar` (the login message says so). It holds only what the Mac needs to
get started; ostrobar itself is downloaded later, at your first login, as you.

> **With t2linux's own image** instead, bring the ostrobar folder over. From another computer, over the
> network: `passwd` and `ip -brief address` on the Mac, then on the other computer
> `scp -r ~/.config/quickshell/ostrobar root@<the Mac's address>:`. Or from a second USB stick:
> `mount /dev/sdb1 /media` (the stick's partition from `lsblk`), then `cp -r /media/ostrobar /root/`.

## 7. Install

```sh
cd /root/ostrobar
bash hardware/macbook-t2/install-arch.sh --dry-run    # optional: the questions, and what it would do
bash hardware/macbook-t2/install-arch.sh
```

It asks for the computer's name, your user name and password, the time zone, the language and the
console keyboard (Swedish is suggested), and whether to encrypt the disk. Then you type **ERASE**, and
it installs, which takes some minutes. Then `reboot` and pull out the stick when the screen goes dark.

## 8. The first login

The Mac starts Arch by itself. Log in on the text console with your user name. As you (not as root):

1. **The network**: the Wi-Fi you used on the stick is already there. If not, a menu opens: choose your
   network.
2. **GitHub**, while ostrobar's repository is private (once it's public, this step is skipped). GitHub's
   own tool asks "Authenticate Git with your GitHub credentials?": press Enter. A line about the
   clipboard failing doesn't matter. Then it shows a code like `F200-3E32`: open
   [github.com/login/device](https://github.com/login/device) on your phone or another computer, type
   the code and allow it. Back on the Mac, press Enter (it can't open a browser itself, and says so)
   and wait a moment: it notices the sign-in by itself.
3. **ostrobar**: its installer downloads it into `~/.config/quickshell/ostrobar` and goes on as on any
   Linux (see [the getting-started tutorial](../tutorials/getting-started.md)).

Afterwards, `start-hyprland` (or the login screen, if you let the installer set one up). Skipped
something? `bash ~/.ostrobar-first-login.sh` runs it again.

## When something doesn't work

- **"A software update is required to use this startup disk"**: Secure Boot is still on (step 2), or
  try the other EFI Boot entry.
- **No Wi-Fi after the install**: Apple's firmware wasn't loaded in the live system. Run
  `get-apple-firmware`; its option 3 downloads it from Apple (choose macOS Monterey, Ventura or Sonoma),
  with the internet another way.
- **No keyboard at the disk passphrase**: the T2's modules are missing from the boot image; from the
  live system: `mount` the disk, `arch-chroot /mnt mkinitcpio -P`.
- More: the [t2linux wiki](https://wiki.t2linux.org), and its
  [Arch FAQ](https://wiki.t2linux.org/distributions/arch/faq/).

What the installer sets up, and why each part: the top of `hardware/macbook-t2/install-arch.sh`.
