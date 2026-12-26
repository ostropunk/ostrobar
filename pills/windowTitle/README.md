# Window title (`windowTitle`)

Shows the title of the window you are using. When there is none, the pill isn't shown. There is nothing to click.

## Settings

Change this under ⚙ → **Pills**. In `config.json`, write `{ "windowTitle": { "maxCharacters": 60 } }` instead of `"windowTitle"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `maxCharacters` | `40` | The longest title, in characters (10 to 200). Longer ones end with "…". When there is little room on the bar, half of this is used |

## What it needs

- Hyprland
