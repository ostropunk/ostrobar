# Third-party notices

ostrobar is under the MIT licence ([LICENSE](LICENSE)). The colour palettes of its themes, in
`themes/`, come from these projects, under their own licences. The theme names are used only to say
where the colours come from; none of these projects made or endorses ostrobar.

| Theme | Files | From | Licence |
|---|---|---|---|
| Everforest | `themes/everforest/` | [sainnhe/everforest](https://github.com/sainnhe/everforest) | MIT |
| Gruvbox | `themes/gruvbox/` | [morhetz/gruvbox](https://github.com/morhetz/gruvbox) | MIT |
| Catppuccin | `themes/catppuccin/` | [catppuccin/catppuccin](https://github.com/catppuccin/catppuccin) | MIT |
| Tokyo Night | `themes/tokyonight/` | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) | Apache-2.0 |
| Rosé Pine | `themes/rosepine/` | [rose-pine](https://github.com/rose-pine/rose-pine-theme) | MIT |
| Nord | `themes/nord/` | [nordtheme/nord](https://github.com/nordtheme/nord) | MIT |
| Dracula | `themes/dracula/` | [dracula/dracula-theme](https://github.com/dracula/dracula-theme) | MIT |

**Changes made**: each theme file holds the project's palette (its colour values and names) and
maps them to the colours ostrobar uses (`colors`). Where a palette lacks a colour ostrobar needs, one
of its own colours stands in, or two are mixed (noted in the file). For the theme of the rest of the
desktop, `theming/apply.py` writes these colours into other apps' config formats.

## MIT

Everforest: Copyright (c) 2019 sainnhe
Gruvbox: Copyright (c) morhetz <morhetz@gmail.com> (as named in gruvbox.vim; the README states MIT/X11)
Catppuccin: Copyright (c) 2021 Catppuccin
Rosé Pine: Copyright (c) 2023 Rosé Pine
Nord: Copyright (c) 2016-present Sven Greb <development@svengreb.de> (https://www.svengreb.de)
Dracula: Copyright (c) 2023 Dracula Theme

Each under this licence:

```
Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Apache-2.0

Tokyo Night (tokyonight.nvim, by folke) is under the Apache License, Version 2.0; the full text is
in [LICENSES/Apache-2.0.txt](LICENSES/Apache-2.0.txt). The Tokyo Night palette was first made by
enkia for Visual Studio Code ([enkia/tokyo-night-vscode-theme](https://github.com/enkia/tokyo-night-vscode-theme), MIT).

## Public transport data

The departure board (`pills/departures/`) shows data it fetches from the provider set in
`config.json`, under that provider's terms; the card names the source and links to it.

| Provider | Data from | Terms |
|---|---|---|
| `sl` | SL's open APIs on [Trafiklab.se](https://www.trafiklab.se/) (SL Transport, SL Journey-planner v2), by Samtrafiken | [Terms and conditions for SL APIs on Trafiklab.se](https://www.trafiklab.se/api/other-apis/sl/licence/): the app must say the data is based on information from Trafiklab.se and link there; the data is always fetched from the API (no copies kept beyond a cache) |
| `transitous` | [Transitous](https://transitous.org) (MOTIS 2), from the operators' open data listed on [transitous.org/sources](https://transitous.org/sources/) under their licences, and [OpenStreetMap](https://www.openstreetmap.org/copyright) (ODbL) | [Usage policy](https://transitous.org/api/): open-source, non-commercial use only, light on its resources; every request names the app, its version and a contact; a visible link to transitous.org/sources and the OpenStreetMap credit. Off in ostrobar until it has a public page to give as that contact |
| `swiss` | [transport.opendata.ch](https://transport.opendata.ch/) (an unofficial API, MIT-licensed software), serving [opentransportdata.swiss](https://opentransportdata.swiss/)'s timetables | [Its docs](https://transport.opendata.ch/docs.html): name the data's source ("Timetable data: opentransportdata.swiss"); no fixed limit, but cache and don't ask the same thing every few seconds (ostrobar: 30 s at most often); the data under [opentransportdata.swiss's terms of use](https://opentransportdata.swiss/en/terms-of-use/) |
| `entur` | [Entur](https://entur.no), Norway's national journey planner | [Terms of service](https://developer.entur.no/terms-of-service): the data under the [Norwegian Licence for Open Government Data (NLOD)](https://data.norge.no/nlod/no/2.0), credit Entur; every request names the app in an `ET-Client-Name` header, which must be real. Off in ostrobar until it has a public page to name |

## Theme wallpapers

A theme's `"wallpaper"` names a painting that the bar downloads the first time the theme is used
(none is shipped). All are public domain, from the [National Gallery of Art](https://www.nga.gov/), Washington,
whose open-access images are released under [CC0](https://creativecommons.org/publicdomain/zero/1.0/);
no credit is required, but here it is. Your own pictures (config.json `wallpaper.pictures`) go before them.

| Theme | Painting | NGA object |
|---|---|---|
| Catppuccin Frappe | Sanford Robinson Gifford, *The Artist Sketching at Mount Desert, Maine*, 1864-1865 | 121618 |
| Catppuccin Latte | Claude Monet, *Waterloo Bridge, Gray Day*, 1903 | 46658 |
| Catppuccin Macchiato | Francesco Guardi, *Santa Maria della Salute*, c. 1770 | 195496 |
| Catppuccin Mocha | Bernardo Bellotto and Workshop, *View of Munich*, c. 1761 | 46163 |
| Dracula Dark | Fitz Henry Lane, *Lumber Schooners at Evening on Penobscot Bay*, 1863 | 57611 |
| Everforest Dark | Albert Bierstadt, *Mount Corcoran*, c. 1876-1877 | 166428 |
| Everforest Light | William Stanley Haseltine, *Narragansett Bay*, 1864 | 150384 |
| Gruvbox Dark | Elizabeth Gilbert Jerome, *American Landscape*, 1872 | 230998 |
| Gruvbox Light | Alexander Helwig Wyant, *Peaceful Valley*, c. 1872 | 50295 |
| High contrast Light | Worthington Whittredge, *Second Beach, Newport*, c. 1878/1880 | 130198 |
| Nord Dark | Albert Bierstadt, *Lake Lucerne*, 1858 | 71503 |
| Rosé Pine Dawn | Fitz Henry Lane, *Becalmed off Halfway Rock*, 1860 | 76213 |
| Rosé Pine Main | Charles-François Daubigny, *Sunset on the River*, 1874 | 195142 |
| Rosé Pine Moon | George Inness, *View of the Tiber near Perugia*, 1872-1874 | 53813 |
| Tokyo Night Day | Frédéric Bazille, *The Western Ramparts at Aigues-Mortes*, 1867 | 66399 |
| Tokyo Night Moon | Claude Monet, *Waterloo Bridge, London, at Dusk*, 1904 | 61377 |
| Tokyo Night Night | Johan Christian Dahl, *View from Vaekero near Christiania*, 1827 | 110104 |
| Tokyo Night Storm | Albert Bierstadt, *Buffalo Trail: The Impending Storm*, 1869 | 166427 |

## Not included

ostrobar uses, but doesn't ship: Quickshell, Hyprland, and the programs and fonts listed in
`dependencies.json` and each pill's `<Name>Config.json`; they're installed separately, each under
its own licence. Icons are Nerd Font characters, drawn by the font you have installed.
