# Settings

You can change almost everything under ⚙ on the bar. This page is for those who would rather write the settings themselves.

Your settings are in `~/.config/ostrobar/config.json`. `ostrobar config open` opens the file in your text editor.

## How the file works

```jsonc
{
    // only write what you want to change
    "theme": "nord/dark",
    "dateTime": { "clock": "12h" }
}
```

- Changes work as soon as you save.
- Leave out what you don't want to change. The bar then uses its own value, from `config.default.json`. Don't edit that file, as updates replace it.
- You can write comments after `//`.
- If there is a mistake in the file, the bar keeps your last working settings and shows ⚠. `ostrobar config problems` says what is wrong.
- ⚠ also points out a misspelled setting, and a pill that is written outside the bar's rows. Where the bar knows what to do, there is a button that
  corrects it. Nothing in your file changes until you press it.
- ⚙ writes to the same file. It keeps your comments.

## Look

| Setting | Default | What it does |
|---|---|---|
| `theme` | `"everforest/dark"` | The [theme](theme-files.md), and which version of it |
| `look` | `{}` | Changes the theme's [sizes](theme-files.md#sizes), such as `{ "cardRadius": 16 }`. `"opacity"` is how solid the background is, in % (30 to 100). `"animation"` is how long animations take, in milliseconds |
| `fonts` | the theme's | `"bar"`, `"desktop"` (your other apps) and `"monospace"` (terminals). `fc-list : family` lists the fonts you have |
| `contrast` | `"theme"` | `"readable"` changes text colours that are hard to read |
| `reduceMotion` | `false` | `true` turns off all animations, and everything that moves by itself |
| `wallpaper` | | Your [wallpapers](theme-apps.md#the-wallpaper) |
| `themeApps` | | Which [other apps](theme-apps.md#in-the-settings-file) follow the theme |
| `cursorColor`, `cursorOutline`, `cursorTheme` | `""` | The [cursor](theme-apps.md#the-cursor) |
| `loginScreenTexts` | `{}` | `{ "welcome": "Hello!" }` changes the text on the login screen. `""` removes it |

## Language and region

| Setting | Default | What it does |
|---|---|---|
| `language` | `"en"` | The bar's language, such as `"sv"`. The names are those of the files in [languages](../../languages/README.md) |
| `dateTime`, `units` | your language's | [Dates, times and temperatures](../how-to/dates-and-units.md) |
| `location` | Stockholm | The place for the weather and the sunset: `{ "name": "Stockholm", "lat": 59.33, "lon": 18.07 }`. `"home"` uses your home. `"keyring"` means that it is saved in your keyring |
| `home` | | Your home, written in the same way |
| `roundHome` | `false` | `true` hides [exactly where your home is](privacy.md#your-location) |
| `roundHomeToMetres` | `200` | By how much, in metres (50 to 10000) |

It is easier to choose your place in the [weather](../../pills/weather/README.md#choose-your-place), and safer: it is then saved in your keyring.

## How the bar behaves

| Setting | Default | What it does |
|---|---|---|
| `hoverPeek` | `true` | Opens a pill's small card when you rest the cursor on it. `false` opens cards only when you click |
| `cardTimes` | | Times in milliseconds: `opens` (180) before a card opens, `closes` (400) before it closes, `fadeIn` (200), `fadeOut` (80), and `indicator` (1500), how long the volume is shown on the screen |
| `awayAfterMinutes` | `5` | After this many minutes without the mouse or keyboard, the pills stop fetching things from the network. What they show goes on, such as the time and countdowns. `0` turns this off. When all screens with the bar are off, the pills rest in any case |
| `afterUpdate` | `"restart"` | Restarts the bar after an update. With any other value, the new version starts the next time you log in |
| `captures` | all is shown | What [screenshots, recordings and screen sharing](setup.md#what-others-may-see) show. Name what to hide, such as `{ "pills": { "mail": "leftOut" }, "apps": { "org.keepassxc.KeePassXC": "leftOut" } }`. An app can also be a `"blackBox"`. `bar` and `popups` are `"shown"`, `"leftOut"` or `"automatic"`, which hides them as soon as a pill or an app is hidden. `"onlyChosenApps": true` hides everything but the apps in `chosenApps`, such as `["kitty"]`. `"sharedScreen": "DP-1"` gives you [an extra screen to share](setup.md#share-an-extra-screen) that shows the screen `DP-1` |
| `prompter` | | [The prompter](../how-to/prompter.md#settings): its speed, size and keys |
| `lens` | | The [magnifying glass](../how-to/accessibility.md#magnifying-glass): `zoom` (1.25–10), `size` (its width, 50–2000) and `borderWidth` (0–50) in pixels, `color` of the border (a theme colour or `#ffb000`) and `inCaptures` (whether screenshots and recordings show it). What you leave out is as in Hyprland's own config |

## Keyboard and accessibility

| Setting | Default | What it does |
|---|---|---|
| `keyboardPeek` | `true` | Opens a pill's small card when you move to it with the keyboard. `false` only shows a ring around the pill |
| `keyboardStart` | `"last"` | Where Super+B starts: `"last"` (where you were), `"left"`, `"center"`, `"right"`, or a pill's name |
| `keyboardVim` | `false` | `true` lets you use h, j, k and l as arrow keys |
| `screenReader` | `false` | The bar notices Orca and Cthulhu by itself. Write `true` for another screen reader |

The shortcuts are in [a file of their own](keys.md#the-shortcuts-file).

## The pills on the bar

`bar` lists the pills. A bar has three parts: `left`, `center` and `right`.

```json
{ "bar": {
    "left": ["workspaces"],
    "center": [{ "clock": ["calendar", "clock"] }],
    "right": ["weather", { "lockKey": { "key": "caps" } }, "settings"]
} }
```

| Write | To get |
|---|---|
| `"weather"` | A pill in a box of its own |
| `{ "clock": ["calendar", "clock"] }` | Several pills in one box. You choose the box's name, here `clock` |
| `{ "lockKey": { "key": "caps" } }` | A pill with settings of its own. This works inside a box too |

If you write `bar`, write all of it: it replaces the usual bar. [All pills and their names](../../pills/README.md).

**These work for every pill**, together with its own settings:

| Setting | What it does |
|---|---|
| `opensAs` | `"card"` or `"panel"`: whether its card grows out of the bar, or opens below it |
| `sideText` | `true` shows its text on a side bar too, not only its icon |
| `hiddenByCards` | `true` hides the pill while another card in the same part of the bar is open |
| `dateTime`, `units` | [Another date format or unit](../how-to/dates-and-units.md#a-different-format-for-one-pill) for this pill |

**For the boxes:**

| Setting | What it does |
|---|---|
| `"anchor": true` | Puts this box, or a certain pill in it, exactly in the middle of the screen |
| `"cardsOpenTowards"` | Which way its cards open: `"left"`, `"right"` or `"center"` |

They are written next to the pills: `{ "clock": ["calendar", "clock"], "anchor": true }`.

## Where the bar is

| Setting | Default | What it does |
|---|---|---|
| `barEdge` | `"top"` | `"top"`, `"bottom"`, `"left"` or `"right"` |
| `barWidth` | `"compact"` | `"wide"` makes a bar on the left or right side wider |

**Several bars on one screen:** give each side its own pills. `side` is for the left and right sides.

```json
{ "bar": {
    "top": { "left": ["workspaces"], "center": ["clock"], "right": ["settings"] },
    "side": { "left": { "width": "wide", "top": ["launcher"], "middle": [], "bottom": ["power"] } }
} }
```

**Different screens:** `monitors` changes the bar on one screen. `hyprctl monitors` shows the names.

```json
{ "monitors": {
    "DP-1": { "barEdge": "bottom" },
    "HDMI-A-1": { "left": ["workspaces"], "center": ["clock"], "right": [] },
    "HDMI-A-2": false
} }
```

- `DP-1` has the usual pills, at the bottom.
- `HDMI-A-1` has its own pills.
- `HDMI-A-2` has no bar.

## When there is too little room

On a narrow screen, some pills shrink or move away. They come back when there is room. Pills with `"hideFirst": true`, such as the audio bars, go first.

`giveWay` says what happens next, in order:

```json
{ "giveWay": ["shrink music", "shrink departures", "move weather"] }
```

- `shrink` makes a pill shorter. The music shows only its play button, for example.
- `move` moves a pill's whole box to a second row. Press ⋯ on the bar to see it.
- `[]` turns this off.

If that isn't enough, the bar moves more boxes by itself. It never moves the one with the notifications, or the first and last on the bar.

With `"overflow": "scroll"`, there is no second row. You scroll the bar sideways instead.

## More

| Setting | What it is |
|---|---|
| `automations`, `automationsOn`, `nightLightExceptions` | [Automations](../how-to/automations.md) |
| `modes` | [Modes](../how-to/bar-modes.md) |
| `extras`, `services` | [What pills share](../how-to/pills-together.md) |
