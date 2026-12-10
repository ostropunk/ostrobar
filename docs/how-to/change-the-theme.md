# Change the theme

- **Pick one**: ⚙ → a scheme's row → a variant's chip (hover a chip to see its colours). Or
  `"theme": "gruvbox/light"` in your config. The themes there are:
  [the config reference](../reference/config.md#the-look).
- **Light ↔ dark on a key**, in `hyprland.lua`:
  ```lua
  hl.bind(mainMod .. " + SHIFT + T", hl.dsp.exec_cmd("qs -p ~/.config/quickshell/ostrobar ipc call theme toggle"))
  ```
- **By the time of day**: [automations](automations.md).
- **Easier to read**: the **High contrast** theme (dark or light: every text colour at least 7:1,
  WCAG AAA), or keep your theme and set ⚙ → **All settings →** → **Look** → **Contrast** →
  readable (`"contrast": "readable"`): faint and coloured text is made just dark or light enough
  for WCAG AA (4.5:1). `python3 devtools/contrast.py` shows how each theme measures.
- **No animation**: ⚙ → **All settings →** → **Look** → **Motion** → reduced (`"reduceMotion": true`):
  everything opens and changes at once, and nothing blinks, scrolls or moves by itself.
- **Your own wallpaper per theme**: in your config,
  ```jsonc
  "wallpaper": {
      "pictures": {
          "everforest/dark": "~/Pictures/forest.jpg",   // one theme
          "gruvbox": "~/Pictures/warm/",                 // a scheme; a folder: one of its pictures per theme
          "light": "~/Pictures/day.png",                 // every light theme
          "default": "~/Pictures/firewatch.png"          // everything else
      }
  }
  ```
  Without any, each theme gets a gradient in its colours. Needs hyprpaper (the wallpaper in
  [the themed apps](../reference/theme-apps.md)).
- **Sizes, transparency, fonts**: ⚙ → **All settings →** → **Look**, or `look` and `fonts` in your config. Blur
  behind a see-through bar: one line in `hyprland.lua` (it takes effect when the bar starts):
  ```lua
  hl.layer_rule({ name = "ostrobar-blur", match = { namespace = "^ostrobar$" }, blur = true, ignore_alpha = 0.1 })
  ```
- **Your own theme**: [make a theme](make-a-theme.md).
