# Theme files

The format of a theme, of a pill's own look, and of the templates for the apps that follow the theme.
Making one step by step: [the how-to guides](../how-to/).

## A theme

`<scheme>/<variant>.json`, JSON with `//` comments: the bar's in `themes/`, yours in
`~/.config/ostrobar/themes/` (yours win over the bar's of the same name). A theme has:

- `name`: the scheme's name (`"Gruvbox"`), the same in each of its variants; `variant`: this one's
  (`"Light"`); `order`: where its chip goes in the settings card (1, 2, …)
- `light`: `true` for a light variant (the apps in the theme go light too, and pills use their `light.json`)
- `inherits`: another theme it builds on (normally `"base"`: `themes/base.json`; one level only,
  so a theme inheriting a variant gets nothing from base); everything the theme leaves out
  comes from there, and whatever it does set wins (objects like `colors` or `icons` merge key by
  key)
- `palette`: its own colours, under any names it likes
- `colors`: what the bar uses, each a palette name or a colour (`"#83C092"`)
- `icons`: every icon the bar shows, by name: a Nerd Font glyph, an emoji or any text
- `font` (`family`, `size`), `animation` (`duration`)
- `desktop`: the apps' font and icon theme ([below](#the-apps-font-and-icons))
- `wallpaper`, `cursor`: the theme's own picture and pointer ([below](#its-wallpaper-and-pointer))
- `made`: `{ "base", "harmony", "set", "pins" }`, written by ⚙'s theme editor: the colour and harmony it was made from (`"set": true` with the set palette; `"pins"`: the colours set by hand, `{ "error": "#rrggbb", … }`). The editor goes on from it when this theme is on
- `sizes` (below)

Everything a theme leaves out comes from `themes/base.json`: the icons, the font, the sizes and
the roles. So a theme is mostly a palette and the names that point into it:

```jsonc
{
    "name": "Everforest", "variant": "Dark", "order": 1,
    "inherits": "base",
    "palette": { "bg0": "#2D353B", "bg1": "#343F44", "fg": "#D3C6AA", "aqua": "#83C092", … },
    "colors": { "bg": "bg0", "bgRaised": "bg1", "text": "fg", "aqua": "aqua", …, "accent": "blue" }
}
```

## Colours

What the bar paints with, set in `colors`:

| Name | For |
|---|---|
| `bg` | pills and cards |
| `bgRaised` | rows, tabs and fields on a card |
| `bgHigh` | hover on raised things, chips, separators |
| `border` | card borders, selected chips |
| `bgSelect` | text selection |
| `text`, `textSoft`, `textDim`, `textFaint` | text, from strongest to faintest |
| `red`, `orange`, `yellow`, `green`, `aqua`, `blue`, `purple` | hues, for whatever is told apart by colour (calendars, weather, train lines, power actions, a tab's own colour) |
| `accent` | focus, links, hover, what's open or selected (base: `aqua`) |
| `highlight` | the current one: today, the playing track, a toggle that's on, progress (base: `green`) |
| `success` | running, done, fine (base: `green`) |
| `warning` | needs a look: new, paused, snoozed, limited (base: `yellow`) |
| `error` | errors, critical, ringing, offline, muted (base: `red`) |
| `textOnAccent` | text on an accent- or hue-coloured background (base: `bg`) |
| `buttonText`, `buttonHover` | workspace names, a hovered icon |
| `focused`, `urgent` | the focused workspace (a shown special workspace), an urgent one |
| `muted` | do not disturb, muted sound |

The last six are **roles**: what a colour means. `themes/base.json` gives each a hue, and a
theme picks its own in `colors`, as another colour's name (`"accent": "blue"`), a palette name or
`"#rrggbb"`. In a pill, use a role for a meaning (a focused field is `Theme.accent`, an error
`Theme.error`) and a hue only for things told apart by colour, so a theme can move the meanings
without repainting the weather.

A colour missing from the theme shows up magenta, with a warning in the log. Use these names in
a pill rather than colours of its own, so it follows the theme.

**A light theme** says `"light": true` and works the other way round: raised things (`bgRaised`,
`bgHigh`, `border`) are darker than `bg`, and `focused`, `urgent` and `muted` are pale backgrounds
for the dark text. `textOnAccent` stays `bg`, light on the hues. The tray puts a backing behind
the apps' icons, which are drawn for the system's (dark) icon theme: `pills/tray/themes/light.json`
`{ "colors": { "iconBg": "textFaint" } }`, used on every light theme. The light variants
(`catppuccin/latte`, `gruvbox/light`, `tokyonight/day`, `rosepine/dawn`, `everforest/light`) do all this.

## Sizes

| Size | Base | For |
|---|---|---|
| `barHeight` | 34 | the bar |
| `pillHeight` | 24 | a box |
| `radius` | 5 | a closed box's corners |
| `cardRadius` | 12 | an open card's or panel's corners |
| `tabRadius` | 8 | the tabs' lower corners along an open card |
| `boxGap` | 4 | between the boxes on the bar |
| `panelGap` | 14 | from the box down to its panel (the bridge's length) |
| `flareTop` / `flareBottom` | 5 / 9 | the bridge's curves into the box and into the panel |
| `panelMargin` | 12 | how close a panel comes to the screen's edges |

**Steps**, in `"sizes"` too: `unit` (4 px; gaps and margins are ½–8 of it: `Theme.space(k)`,
controls 6: `Theme.control`) and `column` (200 px; cards are XS 1½, S 2, M 3, L 4, XL 5 of it:
`Theme.card("S")`, never wider than the screen).

**Text sizes**, in `"font"`: `size` (14) for the bar's own text, and `sizes` for the rest by name:
`tiny` 10, `small` 11, `body` 12, `medium` 13, `title` 16 (px at 100 %; QML: `Theme.fs("small")`), and `icon`
for a pill's icon (`size` + 1 when not set; QML: `Theme.iconSize`, or `Glyph { icon: true }`).

`config.json`'s `"look"` sets any of these, `animation` (ms), and `scale` (%, 75–200: every size
and text size at once, the whole bar bigger or smaller), over every theme; All settings' sliders
write it. A value outside the sliders' range (e.g. `cardRadius` 0–30, `panelGap` 6–60, `animation`
0–1000) is held to the nearest end, and the log says so.

## Icons

**Icons** are used as `Theme.icon("bell")`. The names are grouped in `themes/base.json`
(general, bar, clock, music, notifications, launcher, mail, Bluetooth and sound, SL, weather).
A few work differently:

- **One glyph, several names.** The same glyph can carry several names where it means different
  things (`copied` in the launcher and `current` in the sound card are the same tick), so a theme
  can change one without the other.
- **`battery`** is a list of eleven icons: empty, 10 % … 90 %, full.
- **`workspace.<name>`** is a named workspace's own icon (`workspace.steam`). Without one, it
  falls back to `workspace`.
- **A fallback.** `Theme.icon(name, fallback)` returns the fallback, quietly, when the theme
  doesn't have the name. Without a fallback, a missing icon shows as `?` and is logged. A new
  pill can ship its own default this way, and a theme can still change it.

## The apps' font and icons

`desktop` (in `themes/base.json`; a theme can set its own) is what the apps in the theme get:
`font` (`family`, `monospace`, `size`) for GTK, Qt and kitty, `icons` (`dark`, `light`: an icon
theme for each) for GTK and Qt, and `nvim`: the theme's nvim colour scheme
(`"desktop": { "nvim": "catppuccin-latte" }`).

## Its wallpaper and pointer

Both optional, both only for the apps in the theme that follow it (themeApps `wallpaper`, `cursor`), and
yours (config.json, ⚙ → Theme) go before them.

- `wallpaper`: `{ "url": "https://…", "licence": "Public domain", "credit": "Tom Thomson, The Jack Pine" }`.
  A picture you may share: name its licence and whose it is. It's downloaded the first time the
  theme is used and kept as `~/.local/share/ostrobar/wallpapers/<scheme>-<variant>.<ext>`; another
  `url` downloads it again. Without one (or offline before it's there): a gradient in the theme's colours.
- `cursor`: `{ "color": "orange", "outline": "bg" }`, the bar's own cursor in these colours of the
  theme (else the accent and the text colour), or `{ "theme": "Bibata-Modern-Ice" }`, an installed
  cursor theme as it is (not installed: the coloured one).

## A pill's own look

In the pill's folder, JSON like a theme's (`colors`, `icons`):

```
pills/<name>/themes/default.json             its look, whatever the theme
pills/<name>/themes/light.json               optional: changes for every light theme
pills/<name>/themes/<scheme>/<variant>.json  optional: changes for one theme only (gruvbox/dark.json, …)
```

```jsonc
// pills/music/themes/default.json: the theme's yellow, the text that goes on hues
{ "colors": { "pill": "yellow", "text": "textOnAccent" } }
// pills/music/themes/light.json: on a light theme a pale yellow with darker text
{ "colors": { "pill": "yellow 40% bg", "text": "text 50% #000000" } }
```

Each wins over the one above it, key by key (`colors`, `icons`): the current theme's file over
`light.json` (on a light theme) over `default.json`. Values are a
colour, one of the theme's colour names (`"bg"`, `"text"`: it then follows the theme), one of
its palette names, or a mix of two of these, `"a N% b"` (a at N % over b: `"yellow 40% bg"` a pale
yellow, `"text 50% #000000"` darker text). Edit a file and the pill follows straight away.

| Pill | Colours |
|---|---|
| `music` | `pill`, `text` (the theme's yellow with `textOnAccent`, so music is the yellow one in every theme; light themes: a pale yellow with darker text, as their yellows are mid-tones) |
| `musicClient` | `icon` (the theme's yellow, like the music pill) |
| `departures` | `board`, `text`, `textDim`, `chip`, `rule`, `alert`, `time`; lines by kind of transport `metro`, `train`, `bus`, `boat` (used when the provider sends no colour of its own, or with `lineColors: "theme"`; trams get an outline); and SL's tunnelbana lines `metroBlue`, `metroRed`, `metroGreen` (by default the theme's colours, so it fits any theme; a theme file can make it a real board) |
| `example` | `icon`, and the icon `example` (aqua; yellow with Gruvbox dark, from `themes/gruvbox/dark.json`) |

(In a pill's code: `PillTheme { id: look; name: "music" }`, then `look.color("pill")` and
`look.icon("name")` wherever it would write a colour or an icon.)

## The apps' templates

In `theming/`: the app's own config format, filled by `theming/apply.py` when the theme changes
and written to `~/.local/state/ostrobar/theme/`.

- **In a template**, `{{accent}}` is a colour as `#rrggbb`, `{{accent:hex}}` as `rrggbb` (for
  Hyprland's `rgba(…ff)`) and `{{accent:rgb}}` as `r,g,b` (KDE colour schemes); `{{bg:dim}}` darker (a fifth, a little on a light
  theme). Also: `{{theme}}`
  the theme's name, `{{app}}` the app (a template for several, `mozilla.css`), `{{scheme}}` `light` or `dark`, `{{adw}}` `adw-gtk3` or `adw-gtk3-dark`,
  `{{font}}`, `{{monoFont}}`, `{{fontSize}}` and `{{icons}}` from its `desktop`, `{{barFont}}` the
  bar's font. Use the colour names every theme has (the surfaces, text, hues and roles in
  [Colours](#colours)); a name the theme lacks is logged and that app keeps its file.
