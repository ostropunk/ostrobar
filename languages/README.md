# Languages

The bar's text is written in English in the code (`L.t("Today")` in QML, `self.t("Inbox")` in
the mail backend) and looked up in the file of the language that's on: `languages/<code>.json`.
The installer reads the same files (`T "…"` in `install.sh`, `tr("…")` in `commands/install.py` and the
pills' setups, through `elements/scripts/lang.py`): your config's `"language"`, else the system's (`LANG`),
else English; the bar passes its own to what it opens (⚙ → Set up).
Every Python script of the bar takes its text through `elements/scripts/lang.py` (`tr("…")`, and
`n(…)` for a number; a Python pill's `pill.t` / `pill.n` hand over to it): the pill's own
`languages/<code>.json` first (the pill a script is in), then here; a pill of your own brings its
translations along. No script reads these files by itself (`tests/lang_test.py`).

> **Not reviewed yet:** every language here except Swedish (and English, the code's own) was
> translated without a native speaker checking it. They're complete, but expect odd wording. A
> fix is an edit to the file: change the right-hand side of the entry.

```jsonc
{
    "name": "Svenska",          // how the settings card shows it
    "locale": "sv_SE",          // dates, month and day names (a Qt locale name)
    "decimal": ",",             // the decimal mark, 2,4 (Python pills' pill.n; the bar takes it from the locale)
    "packages": [],             // optional: what the language needs, e.g. ["noto-fonts-cjk"] (a font), an input method
    "strings": {
        "Today": "Idag",
        "closes in %1 s": "stängs om %1 s"     // %1, %2 …: filled in by the code
    }
}
```

`"packages"` is for a script the theme's fonts don't cover (Japanese: `noto-fonts-cjk`): the
install helper offers them when the language is yours.

`en.json` has no strings: English is the code's own language, the file only names it.
Anything a file doesn't translate (missing, or `""`) shows in English.

## Numbers: plural forms

A text with a number in it isn't written once per number ("1 minute", "2 minutes" …): the code gives its
English forms, `L.n({ one: "in %1 minute", other: "in %1 minutes" }, n)`, and a language file translates
it under the `other` text with the forms its language uses (the names are CLDR's):

```jsonc
"in %1 minutes": { "one": "om %1 minut", "other": "om %1 minuter" },              // most languages
"in %1 minutes": { "one": "za %1 minutę", "few": "za %1 minuty", "many": "za %1 minut" },   // Polish
"in %1 minutes": { "other": "%1分後" }                                              // Japanese
```

Which form a number takes is `pluralOf` in `elements/L.qml` (Romanian one/few/other, French 0 and 1 as
"one", Icelandic 21, 31 … as "one"). `devtools/lang-check.py` says when a language lacks a form it needs.

## Choosing one

- `"language": "sv"` in `config.json`: the file name without `.json`
- the ⚙ settings card lists every file here and writes your choice into `config.json`
- `qs -p ~/.config/quickshell/ostrobar ipc call lang set sv` switches for now (`lang get` tells
  the current one)

## Adding a language

1. Copy `sv.json` to `<code>.json`, e.g. `de.json`: a copy of a complete file has every entry.
2. Set `"name"` (in the language itself: "Deutsch") and `"locale"` (`de_DE`). A script the Linux
   text console has no font for (Japanese, Chinese, Korean …): `"console": false`, so the installer
   is in English there (and in your language in a terminal on the desktop).
3. Translate the right-hand side of each entry. Keep `%1`, `%2` … where they fit in the
   sentence; their order may change. An entry you can't translate yet: leave it as it is, or `""`.
   `"[Y/n]"` and `"[y/N]"` take your language's letters for yes and no (`"[J/n]"`, `"[S/n]"`): the
   installer then takes those letters as answers too (y and n always work).
4. It shows up in the settings card straight away. Edits to the file show live too.
5. `devtools/lang-check.py de` lists what's still missing, empty, or no longer used.

## When the code changes

New text in the code is English until the files catch up. `devtools/lang-check.py` (all languages)
prints each missing entry as a line ready to paste into `"strings"`, and lists entries whose
English is gone from the code (reworded text: update the key, or remove the entry). It exits
with status 1 while anything is missing.

Text in a new pill: write it as `L.t("…")` in English and add it to the files here, like any
other. Use `%1` for values instead of building sentences from pieces, so other languages can
order the words their own way.
