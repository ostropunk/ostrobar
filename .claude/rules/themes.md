---
paths:
  - "themes/**"
  - "theming/**"
  - "elements/Theme.qml"
---

# Themes and theming other apps

- A new colour or icon goes in `themes/base.json`, so every theme has it.
- Text must stay readable: `python3 devtools/contrast.py [theme]`; `tests/contrast_test.py` enforces it.
- Colours as roles where they mean something (`accent`, `error` …), hues where things are told apart.
- A template in `theming/` changes another app's files: `tests/apply_test.py` covers the browsers;
  turning an app off puts its files back exactly.
- A palette or icon set from elsewhere: only with a licence that allows redistributing it, listed in
  `THIRD-PARTY.md`.
- Reference: [theme-files.md](../../docs/reference/theme-files.md), [theme-apps.md](../../docs/reference/theme-apps.md).
