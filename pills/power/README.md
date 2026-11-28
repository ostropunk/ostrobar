# power

Lock, suspend, hibernate, reboot, shut down. Hibernate, reboot and shut down ask for a second click.

## Settings

<!-- generated: settings -->
None.
<!-- /generated -->

## Requirements

<!-- generated: requirements -->
Packages (Arch): `systemd`, `hyprlock`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

## How it works

Lock is `pidof hyprlock || hyprlock`.
