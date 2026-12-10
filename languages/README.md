# Languages

Every text the bar shows is looked up by a **key** that says what it is, in the file of the
language that's on. Each pill keeps its own words, in `pills/<name>/languages/<code>.json`; the
bar's own (shared words: OK, Cancel, the days of the week) are here, in `languages/<code>.json`.
These files here also name each language, its locale and its decimal mark.

```qml
L.t("mail.notification.reply_placeholder", { name: sender })     // QML
```
```python
tr("updates.notification.count", count=3)                       # Python (elements/scripts/lang.py)
```
```sh
python3 -I elements/scripts/lang.py say lockKey.install.done   # a shell script (under sudo: the
                                                                # language of whoever ran sudo)
```

The key's first part is the pill (its folder's name), or `bar` for the words here; the rest names
the text in that file's `"text"`. A pill asks only for its own keys and the bar's
(`tests/langkeys_test.py`). The text is looked up in the language's file, then in the pill's
`en.json` (the English, where every text starts), else the key itself shows and the log says so.
Which language: your config's `"language"`, else the system's (`LANG`), else English; the bar passes
its own to what it opens (⚙ → Set up).

```jsonc
// pills/mail/languages/sv.json
{
    "text": {
        "card.title": "E-post",
        "notification.reply_placeholder": "Svara {name}…",       // {name}: filled in by the code
        "card.unread": { "one": "{count} oläst", "other": "{count} olästa" }   // a number's forms
    },
    "from": { "card.title": "3fa2b1c4", … }     // written by devtools/lang-check.py --confirm
}
```

Keys are short and grouped by where the text shows: `card.…`, `notification.…`, `settings.…`,
`setup.…`. Values go in by name, `{name}`, never pieced together, so each language orders the words
its own way. A key put together in the code (`L.t("weather.condition." + code)`) is fine: every key
with that start counts as used.

> **Moving to keys:** older text is still written as its English (`L.t("Today")`) and translated in
> these files' `"strings"`; pill by pill it moves to keys. Both work meanwhile; a key is told apart by
> its shape (`word.word`, no spaces). `devtools/lang-convert.py <pill>` moves a pill in one go (its calls
> rewritten, keys made from the English, translations brought along); `devtools/lang-keys.py` does it from a map of keys and the
> English they were builds its files from the translations here; `--prune` then takes out what no
> code says any more.

> **Not reviewed yet:** every language here except Swedish (and English, the code's own) was
> translated without a native speaker checking it. They're complete, but expect odd wording. A
> fix is an edit to the file: change the right-hand side of the entry.

## A language's file here

```jsonc
{
    "name": "Svenska",          // how the settings card shows it
    "locale": "sv_SE",          // dates, month and day names (a Qt locale name)
    "decimal": ",",             // the decimal mark, 2,4 (the Python side; the bar takes it from the locale)
    "packages": [],             // optional: what the language needs, e.g. ["noto-fonts-cjk"] (a font), an input method
    "text": { "cancel": "Avbryt" },     // the bar's own words by key: L.t("bar.cancel")
    "strings": {                        // (before the keys) the English text in the code → its translation
        "Today": "Idag",
        "closes in %1 s": "stängs om %1 s"     // %1, %2 …: filled in by the code
    }
}
```

`"packages"` is for a script the theme's fonts don't cover (Japanese: `noto-fonts-cjk`): the
install helper offers them when the language is yours.

Anything a file doesn't translate (missing, or `""`) shows in English.

## Numbers: plural forms

A text with a number in it isn't written once per number ("1 minute", "2 minutes" …): its entry has
the forms its language uses (the names are CLDR's), and the code gives the number as `count`:

```jsonc
"departure.in": { "one": "om {count} minut", "other": "om {count} minuter" },                // most languages
"departure.in": { "one": "za {count} minutę", "few": "za {count} minuty", "many": "za {count} minut" },  // Polish
"departure.in": { "other": "{count}分後" }                                                     // Japanese
```

Which form a number takes is `pluralOf` in `elements/L.qml` (Romanian one/few/other, French 0 and 1 as
"one", Icelandic 21, 31 … as "one"). `devtools/lang-check.py` says when a language lacks a form it needs.
(Before the keys: `L.n({ one: "in %1 minute", other: "in %1 minutes" }, n)`, translated under the
`other` text.)

## Choosing one

- `"language": "sv"` in `config.json`: the file name without `.json`
- the ⚙ settings card lists every file here and writes your choice into `config.json`
- `qs -p ~/.config/quickshell/ostrobar ipc call lang set sv` switches for now (`lang get` tells
  the current one)

## Adding a language

1. Copy `sv.json` to `<code>.json`, e.g. `de.json`, here and in each pill's `languages/`: a copy of
   a complete file has every entry.
2. Set `"name"` (in the language itself: "Deutsch") and `"locale"` (`de_DE`). A script the Linux
   text console has no font for (Japanese, Chinese, Korean …): `"console": false`, so the installer
   is in English there (and in your language in a terminal on the desktop).
3. Translate the right-hand side of each entry. Keep `{name}` (and, in `"strings"`, `%1`, `%2` …)
   where they fit in the sentence; their order may change. An entry you can't translate yet: `""`.
   `"[Y/n]"` and `"[y/N]"` take your language's letters for yes and no (`"[J/n]"`, `"[S/n]"`): the
   installer then takes those letters as answers too (y and n always work).
4. It shows up in the settings card straight away. Edits to the files show live too.
5. `devtools/lang-check.py de` lists what's still missing, empty, or no longer used; then
   `devtools/lang-check.py de --confirm` notes which English each translation was made from.

## When the code changes

- **New text:** a key in the pill's code, its English in the pill's `en.json`, its translation in
  the pill's other files. `devtools/lang-check.py` lists a key the code asks for that `en.json`
  lacks, an entry no code asks for, and what each language is missing.
- **Changed English:** each translation was made from an English text (its hash in `"from"`).
  When that English changes, `lang-check` lists the entry as "needs a look": check the translation,
  fix it if it no longer fits, then `devtools/lang-check.py --confirm`.

It exits with status 1 while anything is missing or needs a look (`tests/run.sh` runs it).
