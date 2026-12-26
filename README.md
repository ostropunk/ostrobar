# ostrobar

ostrobar is a vibe coded status bar written in Rust for [Hyprland](https://hypr.land) on Linux. It is mainly made for me. 
The bar itself is built up by widgets, called **pills**. You can choose which pills you want and where they sit.

A pill shows things like the time, the weather, your next bus and your unread mail. Most pills have a peek view and an expanded view.
Hover a pill to peek at more information. Click a pill to open a card where you can see more and do more.

Each pill is its own program that communicates with and through the bar. You can choose what is running, 
and what each pill shares with other parts of the bar. 

Group pills in pillboxes to organize them on any of the four sides of your screen. Have different pills on different screens.
Create modes for certain tasks, like game mode or creative mode, hiding or closing the pills that you don't use.

Fully configurable through json or the optional settings pill, with a one config to rule them all mindset. The bar writes to 
Hyprland-config and themes other apps in one place.

![The calendar's card is open under the bar, with a month and the events of the day](docs/pictures/calendar.webp)

## What it can do

- **Everyday information:** clock with timer and alarms, calendar, weather, a departure board and a map
- **Messages:** notifications, a mail client, and shortcuts that open special workspaces 
- **Sound:** volume, and controls for the music that is playing
- **Your computer:** network, Bluetooth, battery, brightness, processor and memory use, and waiting updates
- **Tools:** an app launcher, screenshots, screen recording, streaming and a prompter
- **Privacy:** hide single pills and apps from others in screenshots, recordings and screen sharing
- **Windows:** workspaces, the active window's title, and the icons of apps running in the background

| | |
|---|---|
| ![The music card, with the cover, the buttons and the queue](docs/pictures/music.webp) | ![The weather card in a light theme, with the next hours and days](docs/pictures/weather.webp) |

The bar comes with several themes and languages. It can be used with the mouse, with the keyboard alone, or with a screen reader.

## Get started

1. [Install ostrobar](docs/how-to/install.md). This works on most Linux distributions that have Hyprland.
2. Answer the questions in the set-up. It starts by itself after `install.sh`, and otherwise with `ostrobar setup`.
3. Click ⚙ on the bar to change anything later.

## Guides

- [Change the look](docs/reference/config.md#look): the theme, the size of the bar and the fonts
- [Use the keyboard](docs/reference/keys.md): the shortcuts, and how to change them
- [Dates, times and temperatures](docs/how-to/dates-and-units.md): choose how they are written
- [Themes in your other apps](docs/reference/theme-apps.md): give your terminal, browser and other apps the bar's colours
- [The prompter](docs/how-to/prompter.md): a text to read while you present or record, which is hidden in recordings
- [Draw on the screen](docs/how-to/drawing.md): point things out while you present or record, with wayscriber
- [Automations](docs/how-to/automations.md): for example, a dark theme after sunset
- [Modes](docs/how-to/bar-modes.md): for example, a smaller bar while you play a game
- [Let pills work together](docs/how-to/pills-together.md): for example, show the weather in the calendar
- [What others may see](docs/reference/setup.md#what-others-may-see) (**Captures** in ⚙): hide pills and apps when you record or share your screen
- [Accessibility](docs/how-to/accessibility.md): screen reader, larger text, a magnifying glass and other aids
- [If something is wrong](docs/how-to/if-something-is-wrong.md): what ⚠ means, and what to do
- [Settings](docs/reference/config.md): every setting, for those who prefer to write them in a file
- [Commands](docs/reference/commands.md): control the bar from a terminal or a script
- [Privacy](docs/reference/privacy.md): what is stored about you, and what is sent to others

[Each pill has a page of its own](pills/README.md), with how to use it and its settings.

## Make your own pill

A pill is a small program, and you can write it in any language. Start with one of these:

- [An example in Python](pills/pythonExample)
- [An example in Rust](pills/example)

These pages tell you the rest:

- [Contributing](CONTRIBUTING.md): report a fault, translate, or change the code. There is also a page for [coding agents](AGENTS.md)
- [Developing ostrobar](docs/developing.md): how it fits together, the rules, and how to test
- [The protocol](docs/reference/protocol.md): the messages the bar and a pill send each other
- [Providers of your own](docs/reference/providers.md): get the weather or the departures from a program that you write
- [Theme files](docs/reference/theme-files.md): what is in a theme
- [Languages](languages/README.md): how to translate the bar
- [Decisions](docs/explanation/decisions.md): why ostrobar works the way it does

## Licence

ostrobar is free software under the [MIT licence](LICENSE). Parts made by others are listed in [THIRD-PARTY.md](THIRD-PARTY.md).
