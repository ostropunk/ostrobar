# Theme files

A theme is a file with colours, icons, fonts and sizes. The easiest way to make one is under ⚙ → **Theme**, from a single colour. This page is for those
who want to write the file themselves.

Your own themes are in `~/.config/ostrobar/themes/`. The file's place is its name: `themes/nord/dark.json` is the theme `nord/dark`. If you use the
same name as one of the bar's themes, yours is used.

## An example

```jsonc
{
    "name": "Everforest",
    "variant": "Dark",
    "inherits": "base",
    "palette": { "bg0": "#2D353B", "fg": "#D3C6AA" },
    "colors": { "bg": "bg0", "text": "fg", "aqua": "#83C092", "accent": "blue" }
}
```

To use a theme of your own:

1. Save the file, for example as `~/.config/ostrobar/themes/mine/dark.json`.
2. Choose it under ⚙ → **Theme**, or write `"theme": "mine/dark"` in `config.json`. To only try it, run `ostrobar theme set mine/dark`.

While the theme is in use, changes to the file show as soon as you save. You only write what is different. The rest comes from the theme in `inherits`, which is normally `base`. That theme can in turn inherit another.

## What a theme can have

| Field | What it is |
|---|---|
| `name` | The theme's name, the same in all its versions |
| `variant` | This version's name, such as "Dark" |
| `order` | Its place among the versions in ⚙ |
| `light` | `true` for a light theme. Your other apps then become light too |
| `inherits` | The theme it builds on |
| `palette` | Colours that you name yourself, to use in `colors` |
| `colors` | [The colours the bar uses](#colours). Write a name from the palette, the name of another colour, or a code such as `"#83C092"` |
| `icons` | The bar's icons by name: a character from a Nerd Font, an emoji, or any text |
| `font`, `sizes`, `animation` | [Text and sizes](#sizes) |
| `opacity` | How solid the background is, in % (30 to 100). Normally 100 |
| `desktop` | For your other apps: `font` (`family`, `monospace`, `size`), `icons` (`dark` and `light`, an icon theme for each) and `nvim`, a colour scheme for Neovim |
| `wallpaper`, `cursor` | [Wallpaper and cursor](#wallpaper-and-cursor) |
| `recipe` | Written by the editor in ⚙, so that you can continue where you were. Leave it as it is |

## Colours

| Name | Used for |
|---|---|
| `bg` | The background of the bar and the cards |
| `bgRaised` | Raised parts of a card |
| `bgHigh` | What is under the cursor, and lines between things |
| `border` | Borders |
| `bgSelect` | Selected text |
| `text`, `textSoft`, `textDim`, `textFaint` | Text, from the clearest to the faintest |
| `red`, `orange`, `yellow`, `green`, `aqua`, `blue`, `purple` | Telling things apart, such as calendars and bus lines |
| `accent` | Links, and what is open, chosen or has the keyboard |
| `highlight` | What is current, such as today or the track that is playing |
| `success`, `warning`, `error` | Things that went well, need a look, or went wrong |
| `textOnAccent` | Text on top of `accent` or another strong colour |
| `buttonText`, `buttonHover` | `buttonText`: the text of a button. `buttonHover`: a pill's icon under the cursor, and while its card is open |
| `focused`, `urgent` | The workspace you are on, and one that wants attention |
| `muted` | Do not disturb, and muted sound |

In a light theme, let raised parts be darker than `bg`. Make `focused`, `urgent` and `muted` pale, as they have dark text on them.

## Sizes

Sizes are in pixels, for a screen at 100 %. The user's own `look` setting goes first.

| In `sizes` | Usual size | What it is |
|---|---|---|
| `barHeight` | 34 | The height of the bar |
| `pillHeight` | 24 | The height of a box |
| `radius` | 5 | How round a box's corners are, at most half of `pillHeight` |
| `cardRadius` | 5 | The same for cards |
| `tabRadius` | 5 | The same for the pills along an open card |
| `boxGap` | 4 | The space between boxes |
| `panelGap` | 14 | The space between the bar and a panel |
| `flare` | 7 | The curve that joins a panel to the bar |
| `panelMargin` | 12 | The space between a panel and the edge of the screen |
| `unit` | 4 | All other spaces are a number of these |
| `column` | 200 | The cards' widths are a number of these |

| In `font` | Usual size | Used for |
|---|---|---|
| `family` | | The font's name |
| `size` | 14 | Text on the bar |
| `sizes` | `tiny` 10, `small` 11, `body` 12, `medium` 13, `title` 16, `display` 34 | Text on cards |

`"animation": { "duration": 280 }` is how long animations take, in milliseconds.

## Wallpaper and cursor

The user's own choices in ⚙ go before these.

```json
{
    "wallpaper": { "url": "https://…", "licence": "Public domain", "credit": "Tom Thomson, The Jack Pine" },
    "cursor": { "color": "orange", "outline": "bg" }
}
```

The picture is downloaded the first time someone uses the theme, so it must be free to share. Without a picture, the wallpaper is a gradient in the theme's
colours.

To use an installed cursor theme instead, write `"cursor": { "theme": "Bibata-Modern-Ice" }`.

## How the editor in ⚙ chooses colours

The editor works out all colours from the one you pick, and makes sure that text is easy to read. The limits are contrast ratios, as defined by the web
standard WCAG:

| Colours | Contrast at least |
|---|---|
| `text` | 7:1 |
| `textSoft`, `textDim`, `accent` | 4.5:1 |
| `textFaint`, and `red` to `purple` | 3:1 |

`success`, `warning` and `error` also differ in brightness, so that they can be told apart without seeing colour. So do `accent` and `highlight`.

If you change a colour by hand, the editor uses it as it is. A line under the colours tells you if something becomes hard to read.

A theme that you save without a name is called `current/dark` or `current/light`. You can't use the name of one of the bar's own themes.
