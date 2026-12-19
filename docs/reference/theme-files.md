# Theme files

A theme is `<scheme>/<variant>.json`, JSON with `//` comments: the bar's in `themes/`, yours in `~/.config/ostrobar/themes/` (yours win
over one of the bar's with the same name). ⚙ → Your own theme makes one from a colour.

| Field | What it is |
|---|---|
| `name` | The scheme's name (`"Gruvbox"`), the same in each variant |
| `variant`, `order` | This one's name (`"Light"`), and its place among them in ⚙ |
| `light` | `true` for a light one: the apps in the theme go light too |
| `inherits` | The theme it builds on, normally `"base"` (`themes/base.json`). One level: that one's own `inherits` isn't followed |
| `palette` | Colours of its own, by any names |
| `colors` | What the bar uses (below): a palette's name, another colour's or `"#83C092"` |
| `icons` | The bar's icons by name: a Nerd Font's character, an emoji or any text |
| `font`, `sizes`, `animation` | Below |
| `desktop` | The apps' `font` (`family`, `monospace`, `size`), `icons` (`dark`, `light`: an icon theme for each) and `nvim`, its colour scheme there |
| `wallpaper`, `cursor` | Below |
| `made` | How ⚙ made it: `base` (a colour), `harmony`, `set` (the set palette), `pins` (colours set by hand). The editor goes on from it |

What a theme leaves out comes from the one it inherits; `colors`, `icons` and other objects are merged name by name.

```jsonc
{
    "name": "Everforest", "variant": "Dark", "order": 1,
    "inherits": "base",
    "palette": { "bg0": "#2D353B", "fg": "#D3C6AA" },
    "colors": { "bg": "bg0", "text": "fg", "aqua": "#83C092", "accent": "blue" }
}
```

## Colours

| Name | For |
|---|---|
| `bg` | Boxes and cards |
| `bgRaised`, `bgHigh` | What's raised on a card; under the pointer, chips, separators |
| `border`, `bgSelect` | Borders; selected text |
| `text`, `textSoft`, `textDim`, `textFaint` | Text, from strongest to faintest |
| `red`, `orange`, `yellow`, `green`, `aqua`, `blue`, `purple` | What's told apart by colour: calendars, weather, lines |
| `accent` | Focus, links, what's open or chosen (base: `aqua`) |
| `highlight` | The current one: today, the track that plays, what's on (base: `green`) |
| `success`, `warning`, `error` | Done; needs a look; wrong (base: `green`, `yellow`, `red`) |
| `textOnAccent` | Text on the accent or a hue (base: `bg`) |
| `buttonText`, `buttonHover` | A button's text, and under the pointer |
| `focused`, `urgent` | The focused workspace, and one that wants attention |
| `muted` | Do not disturb, muted sound |

In a light theme what's raised is darker than `bg`, and `focused`, `urgent` and `muted` are pale, under dark text.

## The editor's colours

Worked out in OKLCH from one colour. Contrast is WCAG's, against `bgRaised`: `text` at least 7:1, `textSoft`, `textDim` and `accent` 4.5:1,
`textFaint` and the hues 3:1. `error`, `success` and `warning` differ in lightness, as do `accent` and `highlight`. A colour set by hand is
taken as it is; the line under the colours says if the theme still holds to this.

Kept without a name it's the theme `current/dark` or `current/light`. With one it's in `themes/<name>/`; a name of the bar's own is refused.

## Sizes

In `sizes`, px at 100 %. `"look"` in your config, or ⚙ → Look, goes before them.

| Size | Base | For |
|---|---|---|
| `barHeight`, `pillHeight` | 34, 24 | The bar, a box |
| `radius`, `cardRadius`, `tabRadius` | 5 | The corners of a box, a card, and the tabs along an open card |
| `boxGap` | 4 | Between boxes |
| `panelGap`, `flare` | 14, 7 | From the bar to a panel, and the curves of the bridge between them |
| `panelMargin` | 12 | From a panel to the screen's edges |
| `unit`, `column` | 4, 200 | The steps of gaps, and of cards' widths |

`font` has `family`, `size` (14, the bar's own text) and `sizes`: `tiny` 10, `small` 11, `body` 12, `medium` 13, `title` 16. `animation` has
`duration` (280 ms).

## Wallpaper and pointer

For the [apps in the theme](theme-apps.md). What you choose in ⚙ → Theme goes before them.

- `wallpaper`: `{ "url": "https://…", "licence": "Public domain", "credit": "Tom Thomson, The Jack Pine" }`, a picture that may be shared.
  It's fetched the first time the theme is on. Without one: a gradient of the theme's colours.
- `cursor`: `{ "color": "orange", "outline": "bg" }`, or `{ "theme": "Bibata-Modern-Ice" }`, one that's installed.
