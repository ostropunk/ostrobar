# Give a pill colours of its own

Some pills have a look of their own that isn't the theme's: the yellow music pill, SL's departure
board. It's in the pill's folder, as JSON like a theme's:

The format, and every pill's colour names: [theme files](../reference/theme-files.md#a-pills-own-look).

For example, a black-and-amber departure board with Gruvbox dark only:

```jsonc
// pills/departures/themes/gruvbox/dark.json
{ "colors": { "board": "#101010", "text": "#ffb000", "textDim": "#a07000" } }
```
