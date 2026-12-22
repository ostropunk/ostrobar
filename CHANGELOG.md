# Changelog

What changed from one version to the next. The newest is first.

## Unreleased

- **Keyring**: updating the bar no longer asks you to unlock the keyring, and nor does opening the capture card.
- **Departures**: when SL has no trip to a place, the card says so, not that there's no contact with SL.
- **Modes**: a mode can run a command when it turns on and another when it turns off, with `onStart` and `onEnd`.
- **Buttons**: a new pill with buttons that run your commands, and switches that turn things on and off. Add as many as you like under ⚙ → **Pills**.
- **Mistakes in the settings file**: ⚠ now also points out misspelled pill settings, pills written outside the bar's rows, and buttons with the same id. It can correct them for you, but only when you press its button.
- Commands in modes and automations can use `${…}` and `$$`. Before, parts of them disappeared.

## 0.2.0

The first release of ostrobar, a status bar for [Hyprland](https://hypr.land) where every part, called a pill, is a program of its own.

- **28 pills**: clock, calendar, weather, departures, map, mail, music, notifications, screenshots, an app launcher and more. Choose the ones you want and where they sit.
- **Looks**: several themes, which your terminal, browser and other apps can follow.
- **Your way**: change everything under ⚙, or in one text file. Use the mouse, the keyboard alone or a screen reader.
- **By itself**: automations, such as a dark theme after sunset, and modes, such as a smaller bar while you play a game.
- **14 languages**: English and Swedish are checked by people who speak them. Help with the others is welcome.
- **Installing**: one command downloads the bar and asks how you want it. It needs Hyprland 0.55 and GTK 4.18, or newer: see [Install ostrobar](https://github.com/ostropunk/ostrobar/blob/main/docs/how-to/install.md).
