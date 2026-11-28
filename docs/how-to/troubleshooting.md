# Troubleshooting

- **See what's wrong**: `qs log -p ~/.config/quickshell/ostrobar`. A mistake in `config.json` or a
  theme file, a pill that isn't there, a colour a theme lacks: it's all there.
- **Something is missing**: `python3 commands/check.py` lists missing packages and fonts;
  `python3 commands/install.py` installs them (and lets you change the pills).
- **The config is broken**: hover the ⚠ for what and where; **Restore the last version that
  worked** or **Reset to defaults** in its card (both back up your file first).
- **A colour is magenta**: the theme lacks a colour the bar uses; the log names it.
- **An icon is `?`**: the theme lacks that icon, or the font doesn't have the glyph.
- **Restart the bar**: `commands/restart.sh` (it starts it through Hyprland, with Hyprland's
  environment; the notification history survives). Editing files needs no restart.
- **An app doesn't follow the theme**: check its set-up and when it changes in
  [the themed apps](../reference/theme-apps.md). A config file of your own where the bar wants a
  link is left alone, and the log says so.
- **Mail shows a lock**: the keyring is locked; click the envelope.
- **Report a bug**: `python3 commands/report.py` gathers the versions, your set-up and the log's
  warnings; [CONTRIBUTING.md](../../CONTRIBUTING.md) has the rest.
