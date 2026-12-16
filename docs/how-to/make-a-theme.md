# Make a theme

A theme is one file, `<scheme>/<variant>.json` (JSON with `//` comments): `gruvbox/light` is
`gruvbox/light.json`. The bar's own are in `themes/`; **yours go in `~/.config/ostrobar/themes/`**,
next to your config, so an update of the bar never touches them. Edit a theme file and the bar
follows straight away, and so do the apps in the theme.

**From one colour, in ⚙ → Your own theme** (its own section, under Theme): pick a colour and a harmony, dark or light; the
bar works out every other colour (text readable on its backgrounds, errors, warnings and successes
told apart by brightness, not only by hue) and shows it at once, the apps in the theme a moment
later. **Set palette** draws the other hues (red, blue, …) from the harmony's too, so the whole theme
keeps to its few hues; errors, warnings and successes move only a little and stay apart by brightness.
Under Colours each dot has its name under it. **Click a dot** to set that colour by hand in the row
that opens: type its #rrggbb or pick it from the screen. It stays as you set it while you change the
rest (ringed), until **Worked out** gives it back. **Click the colour square** in that row (or the
base colour's square) for a **colour picker**: a square, greyer to the left and darker downwards, and
a strip beside it with the hues; a #rrggbb you type shows in it, and the colour's name ("light
green") stands beside it. By the keyboard: ←/→ how strong and ↑/↓ how light in the square, any arrow
on the strip. It stays open until **Set** (or Cancel), and the bar
shows the colour meanwhile.

There's nothing to save: closing ⚙ or **Done** keeps it as your theme **Current**
(`~/.config/ostrobar/themes/current/dark.json` or `light.json`); open the editor again and it goes on
from there. **Cancel** puts back the theme you had. **Save as a new theme** keeps a copy by a name of
its own, `~/.config/ostrobar/themes/<name>/…`, which you can go on editing by hand.

**A new variant** of a scheme: copy one of its variants to `~/.config/ostrobar/themes/<scheme>/<variant>.json`,
give it its own `variant` and `order` (and `"light": true` if it's light), and change the
`palette`. Its chip shows up in the ⚙ card (it lists the themes again each time it opens).
**A new scheme**: a new folder there, `<scheme>/`, with its variants. **One of the bar's themes,
changed**: copy it there under the same name (`everforest/dark.json`) and change your copy: yours
wins over the bar's, and deleting it brings the bar's back. **Just one colour different**: change
it in the theme's `colors`.
A theme based on someone else's palette: check its licence allows sharing it, and add it to
`THIRD-PARTY.md` if you pass your theme on.

Every key, the colour names, sizes and icons: [theme files](../reference/theme-files.md).
