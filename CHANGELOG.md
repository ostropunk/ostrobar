# Changelog

What changed from one version to the next. The newest is first.

## Unreleased

- **Dates, times and temperatures**: all pills are now told how you want them, also those in Python and other languages. Percentages follow your language.
- **Installing**: `install.sh` downloads the bar ready to use instead of building it, and asks before it updates a library that other programs may use.
- **Set-up**: it says in words what changes in your settings before it saves them. Press ? to see the lines in the file.
- **The first version**: every pill is a program of its own.
- **Shortcuts on hover**: a button on a card shows its keyboard shortcut when the pointer rests on it.
- **Capture**: what a recording is of is chosen like its sound, then the red Record starts it; ■ on the pill stops it, and a click elsewhere on the pill opens the card.
- **Departures**: the board comes first. A line under the stop says which lines, which way and how long the walk is; press a part to change it. Several lines, or a whole kind such as the metro, can be chosen. The stop's notices and when it was updated are under the board. The tab shows the walk only when it's nearly time to go.
- **Workspaces**: the current one is coloured to the box's ends. **Calendar**: the month's days have more room above and below.
- **Other distributions**: `install.sh` builds and installs it on Fedora, Debian, Ubuntu, openSUSE, Void and others; NixOS has a flake.
- **Updates**: packages you have just updated are no longer listed after the bar restarts, and a check that fails is tried once more.
- **Keyring**: with KeePassXC the bar has its place after login too, and waits while you unlock it. A locked KeePassXC is no longer taken for no keyring when a place is saved.
- **Shortcuts that clash**: each is told once in the log, with a free key of its own.
