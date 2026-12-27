# Third-party notices

ostrobar is under the MIT licence ([LICENSE](LICENSE)). From elsewhere
come the colour palettes of its themes and the crates it's built with.

## Crates

These crates are fetched when it's built, and end up in the programs:

| Crate | Licence |
|---|---|
| [serde, serde_core](https://github.com/serde-rs/serde) | MIT or Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) | MIT or Apache-2.0 |
| [itoa](https://github.com/dtolnay/itoa) | MIT or Apache-2.0 |
| [indexmap](https://github.com/indexmap-rs/indexmap), [equivalent](https://github.com/indexmap-rs/equivalent), [hashbrown](https://github.com/rust-lang/hashbrown) | Apache-2.0 or MIT |
| [log](https://github.com/rust-lang/log) | MIT or Apache-2.0 |
| [memchr](https://github.com/BurntSushi/memchr) | Unlicense or MIT |
| [zmij](https://github.com/dtolnay/zmij) | MIT |
| [gtk4, gtk4-sys, gdk4, gdk4-sys, gsk4, gsk4-sys](https://github.com/gtk-rs/gtk4-rs) | MIT |
| [glib, glib-sys, gio, gio-sys, gobject-sys, gio-unix, gio-unix-sys, glib-unix, glib-unix-sys, cairo-rs, cairo-sys-rs, gdk-pixbuf, gdk-pixbuf-sys, graphene-rs, graphene-sys, pango, pango-sys, pangocairo, pangocairo-sys](https://github.com/gtk-rs/gtk-rs-core) | MIT |
| [gtk4-layer-shell, gtk4-layer-shell-sys](https://github.com/pentamassiv/gtk4-layer-shell-gir) | MIT |
| [wayland-client, wayland-backend, wayland-protocols, wayland-sys](https://github.com/smithay/wayland-rs) | MIT |
| [downcast-rs](https://github.com/marcianx/downcast-rs) | MIT or Apache-2.0 |
| [async-channel, concurrent-queue, event-listener, event-listener-strategy, parking](https://github.com/smol-rs) | Apache-2.0 or MIT |
| [futures-channel, futures-core, futures-executor, futures-io, futures-task, futures-util](https://github.com/rust-lang/futures-rs) | MIT or Apache-2.0 |
| [bitflags](https://github.com/bitflags/bitflags), [crossbeam-utils](https://github.com/crossbeam-rs/crossbeam), [field-offset](https://github.com/Diggsey/rust-field-offset), [libc](https://github.com/rust-lang/libc), [smallvec](https://github.com/servo/rust-smallvec) | MIT or Apache-2.0 |
| [pin-project-lite](https://github.com/taiki-e/pin-project-lite) | Apache-2.0 or MIT |
| [jiff, jiff-core](https://github.com/BurntSushi/jiff) | Unlicense or MIT |
| [pure-rust-locales](https://github.com/cecton/pure-rust-locales) | MIT or Apache-2.0 |
| [rustix](https://github.com/bytecodealliance/rustix), [linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) | Apache-2.0 (with the LLVM exception or not) or MIT |
| [png](https://github.com/image-rs/image-png), [flate2](https://github.com/rust-lang/flate2-rs), [crc32fast](https://github.com/srijs/rust-crc32fast), [fdeflate](https://github.com/image-rs/fdeflate), [cfg-if](https://github.com/rust-lang/cfg-if) | MIT or Apache-2.0 |
| [resvg, usvg, svgtypes, simplecss](https://github.com/linebender/resvg), [kurbo](https://github.com/linebender/kurbo), polycool, [fearless_simd](https://github.com/linebender/fearless_simd), [filtra, filtra_core, filtra_kernels, filtra_types](https://github.com/LaurenzV/filtra) | Apache-2.0 or MIT |
| [tiny-skia, tiny-skia-path](https://github.com/linebender/tiny-skia) | BSD-3-Clause |
| [foldhash](https://github.com/orlp/foldhash) | Zlib |
| [arrayref](https://github.com/droundy/arrayref) | BSD-2-Clause |
| [bytemuck](https://github.com/Lokathor/bytemuck) | Zlib, Apache-2.0 or MIT |
| [roxmltree](https://github.com/RazrFalcon/roxmltree), [arrayvec](https://github.com/bluss/arrayvec), [data-url](https://github.com/servo/rust-url), [siphasher](https://github.com/jedisct1/rust-siphash) | MIT or Apache-2.0 |
| [strict-num](https://github.com/RazrFalcon/strict-num), [float-cmp](https://github.com/mikedilger/float-cmp), [imagesize](https://github.com/Roughsketch/imagesize), [rgb](https://github.com/kornelski/rust-rgb), pico-args | MIT |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide) | MIT, Zlib or Apache-2.0 |
| [adler2](https://github.com/oyvindln/adler2) | 0BSD, MIT or Apache-2.0 |
| [simd-adler32](https://github.com/mcountryman/simd-adler32) | MIT |
| [mail-parser](https://github.com/stalwartlabs/mail-parser), [mail-builder](https://github.com/stalwartlabs/mail-builder), encodify | Apache-2.0 or MIT |
| [encoding_rs](https://github.com/hsivonen/encoding_rs) | Apache-2.0 or MIT, and BSD-3-Clause (its data) |
| [simdutf8](https://github.com/rusticstuff/simdutf8), [scopeguard](https://github.com/bluss/scopeguard), core_detect | MIT or Apache-2.0 |
| [memoffset](https://github.com/Gilnaa/memoffset), [slab](https://github.com/tokio-rs/slab) | MIT |

The rest only help to build it. They're under MIT or Apache-2.0 too, but for unicode-ident (Unicode-3.0 as
well), target-lexicon (Apache-2.0 with the LLVM exception) and gl_generator and khronos_api (Apache-2.0).

GTK 4, gtk4-layer-shell and the libraries under them (LGPL, MIT) aren't in the programs: they're the system's.

A program that's given out built has to bring these licences' texts along.

## Wayland protocols

`crates/bar/protocols/wlr-output-power-management-unstable-v1.xml` is from
[wlr-protocols](https://gitlab.freedesktop.org/wlroots/wlr-protocols), unchanged. Copyright © 2019 Purism SPC, under the MIT licence.
Its text is in the file, and [below](#mit).

## The cursor

[Bibata](https://github.com/ful1e5/Bibata_Cursor) by Abdulkaiz Khatri, GPL-3.0. Not in the repo: fetched when the cursor is turned on, with its
licence, and recoloured on your computer. Whoever gives out the drawings, or a cursor made from them, does so under the GPL-3.0.

## The font

The bar's font is Hurmit Nerd Font, from [Nerd Fonts](https://github.com/ryanoasis/nerd-fonts), under the SIL Open Font License 1.1. Not in the repo:
`install.sh` fetches it if you don't have it.

## The wallpapers

The themes link to paintings from the [National Gallery of Art](https://www.nga.gov/), Washington: CC0, public domain. Each theme's file
names its own. Not in the repo either.

## Departures

The departures pill shows data from the provider that's chosen, under its terms. The card names the source, with a link.

| Provider | Data from | Terms |
|---|---|---|
| `sl` | SL's open APIs on [Trafiklab.se](https://www.trafiklab.se/) | [Terms](https://www.trafiklab.se/api/other-apis/sl/licence/): say the data is based on information from Trafiklab.se, with a link; no copies beyond a cache |
| `swiss` | [transport.opendata.ch](https://transport.opendata.ch/), serving [opentransportdata.swiss](https://opentransportdata.swiss/) | [Docs](https://transport.opendata.ch/docs.html): name the source; don't ask the same thing every few seconds. The data: [terms of use](https://opentransportdata.swiss/en/terms-of-use/) |
| `entur` | [Entur](https://entur.no) | [Terms](https://developer.entur.no/terms-of-service): [NLOD](https://data.norge.no/nlod/no/2.0), credit Entur; the app named in every request, in `ET-Client-Name` |
| `transitous` | [Transitous](https://transitous.org), from the operators' [open data](https://transitous.org/sources/), and [OpenStreetMap](https://www.openstreetmap.org/copyright) (ODbL) | [Usage policy](https://transitous.org/api/): open source and non-commercial only, light on its resources; the app, its version and a contact in every request; links to the sources and to OpenStreetMap |

## The weather

The weather pill shows data from the service that's chosen, under its terms. The card names the service, with a link.

| Provider | Data from | Terms |
|---|---|---|
| `smhi` | [SMHI](https://www.smhi.se), Sweden | [Terms](https://www.smhi.se/data/om-smhis-data/villkor-for-anvandning): CC BY 4.0. Credit SMHI, say if the data is changed, and don't download the same data again and again |
| `metno` | [MET Norway](https://www.met.no/en) | [Licence](https://api.met.no/doc/License): NLOD 2.0 and CC BY 4.0. [Terms](https://api.met.no/doc/TermsOfService): credit MET Norway, name the app and a contact in every request, and keep a copy instead of asking again |
| `fmi` | [The Finnish Meteorological Institute](https://en.ilmatieteenlaitos.fi) | [Licence](https://en.ilmatieteenlaitos.fi/open-data-licence): CC BY 4.0 |
| `brightsky` | [Bright Sky](https://brightsky.dev/), with data from Germany's weather service, DWD | Bright Sky is free to use. The data has [DWD's terms](https://www.dwd.de/EN/service/legal_notice/legal_notice.html) |
| `openmeteo` | [Open-Meteo](https://open-meteo.com) | [Licence](https://open-meteo.com/en/licence): CC BY 4.0, with a link to Open-Meteo. [Terms](https://open-meteo.com/en/terms): non-commercial use only, and fewer than 10,000 requests a day |

The set-up finds towns with Open-Meteo's search, which has its place names from [GeoNames](https://www.geonames.org) (CC BY 4.0).

## The map

The map pill shows data from these, named under the map with links. All of it is made from [OpenStreetMap](https://www.openstreetmap.org/copyright) (ODbL), except where said.

| For | From | Terms |
|---|---|---|
| Standard, in the theme's colours | [OpenFreeMap](https://openfreemap.org)'s data, in the [OpenMapTiles](https://www.openmaptiles.org) schema | Free to use, with the credit shown |
| Standard, with `themed` off | OpenStreetMap's own tiles | [Tile policy](https://operations.osmfoundation.org/policies/tiles/): the app named, tiles kept for a week, no heavy use |
| Terrain | [OpenTopoMap](https://opentopomap.org/about) | CC BY-SA |
| Cycling | [CyclOSM](https://www.cyclosm.org), on OSM France's servers | OSM France's: light use |
| Public transport | [ÖPNVKarte](https://memomaps.de), memomaps.de | CC BY-SA |
| Humanitarian | [Humanitarian OSM Team](https://www.hotosm.org), on OSM France's servers | OSM France's: light use |
| Search | [Photon](https://photon.komoot.io), komoot | Light use |
| What's there | [Nominatim](https://nominatim.org) | [Usage policy](https://operations.osmfoundation.org/policies/nominatim/): at most one request a second, the app named |
| Routes | [Valhalla](https://valhalla1.openstreetmap.de/), FOSSGIS | Light use |
| Public transport routes | [Transitous](https://transitous.org/sources/), from the operators' open data | As under Departures |

The calendar pill uses Photon too, to find an event's place.

## The themes' palettes

Those in `themes/` come from these projects, under their own licences. Their names only say where the colours
come from; none of these projects made or endorses ostrobar. The High contrast theme, in `themes/highcontrast/`, was made for
ostrobar.

| Theme | Files | From | Licence |
|---|---|---|---|
| Everforest | `themes/everforest/` | [sainnhe/everforest](https://github.com/sainnhe/everforest) | MIT |
| Gruvbox | `themes/gruvbox/` | [morhetz/gruvbox](https://github.com/morhetz/gruvbox) | MIT |
| Catppuccin | `themes/catppuccin/` | [catppuccin/catppuccin](https://github.com/catppuccin/catppuccin) | MIT |
| Tokyo Night | `themes/tokyonight/` | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) | Apache-2.0 |
| Rosé Pine | `themes/rosepine/` | [rose-pine](https://github.com/rose-pine/rose-pine-theme) | MIT |
| Nord | `themes/nord/` | [nordtheme/nord](https://github.com/nordtheme/nord) | MIT |
| Dracula | `themes/dracula/` | [dracula/dracula-theme](https://github.com/dracula/dracula-theme) | MIT |

**Changes made**: each theme file holds the project's palette (its colour values and names) and maps them to
the colours ostrobar uses (`colors`). Where a palette lacks one, one of its own stands in, or two are mixed
(noted in the file).

A theme's `wallpaper` names a painting by its address; none is in this repository. All are from the
[National Gallery of Art](https://www.nga.gov/), Washington, public domain
([CC0](https://creativecommons.org/publicdomain/zero/1.0/)), and the file says which.

### MIT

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

### Apache-2.0

Tokyo Night (tokyonight.nvim, by folke) is under the Apache License, Version 2.0; the full text is
in [LICENSES/Apache-2.0.txt](LICENSES/Apache-2.0.txt). The Tokyo Night palette was first made by
enkia for Visual Studio Code ([enkia/tokyo-night-vscode-theme](https://github.com/enkia/tokyo-night-vscode-theme), MIT).

## Pictures

The pictures of the bar in `docs/pictures` show these paintings as wallpaper. They are from the
[National Gallery of Art](https://www.nga.gov), Washington, and are in the public domain (CC0):

- `calendar.webp`: Albert Bierstadt, Mount Corcoran, c. 1876–1877
- `music.webp`: Johan Christian Dahl, View from Vaekero near Christiania, 1827
- `weather.webp`: William Stanley Haseltine, Narragansett Bay, 1864

The music in them is by Bortom. The covers are shown with permission, and aren't under ostrobar's licence.
