# Languages

ostrobar comes in several languages. This page is for those who want to correct a translation or add a language.

**Only English and Swedish have been checked by someone who speaks the language.** The others are complete, but may have odd wording. Corrections are welcome: send a pull request, or write the better text in
an issue.

## Where the texts are

- The bar's own texts are in `languages/<code>.json`. The code is the language's short name, such as `sv` for Swedish.
- Each pill has its own texts, in `pills/<name>/languages/<code>.json`.

English (`en.json`) is the original. If a text is missing in another language, the English one is shown.

## Correct a translation

Find the text in the file, and change what is on the right side of the colon:

```jsonc
"text": {
    "close": "Stäng",
    "reply_to": "Svara {name}…"
}
```

- Leave the word on the left as it is. The program uses it to find the text.
- Keep words in `{ }` as they are. The program replaces them, here with a name. You can move them to where they fit in the sentence.

## Texts with numbers

Many languages use different forms for one and several. Write each form that your language needs:

```jsonc
"minutes": { "one": "{count} minut", "other": "{count} minuter" }                               // Swedish
"minutes": { "one": "{count} minuta", "few": "{count} minuty", "many": "{count} minut" }        // Polish
"watts": { "one": "{count} wat", "few": "{count} waty", "many": "{count} watów", "other": "{count} wata" }  // Polish, "other" is for 1,5
"minutes": { "other": "{count}分" }                                                              // Japanese
```

The forms have the same names as in the standard CLDR. Most languages use `one` and `other`. The rules for each language are in `plural_form` in
`crates/core/src/language.rs`. If your language needs other rules, they must be added there,
and in `plural_of` in `python/ostrobar.py`, which has the same rules for pills in Python.

## Add a language

1. Copy `en.json` to `<code>.json`, both in `languages/` and in the `languages/` folder of every pill.
2. Fill in the top of the file in `languages/`. See below.
3. Translate the texts.
4. Check that nothing is missing:

   ```sh
   cargo test -p ostrobar-core --test rules
   ```

5. Start the bar and choose the language under ⚙, or with `ostrobar lang set <code>`.

**The top of the file in `languages/`:**

```jsonc
{
    "name": "Svenska",                // the language's name, in the language itself
    "locale": "sv_SE",                // decides the names of days and months
    "longDate": "dddd d MMMM yyyy",   // how a whole date is written
    "decimal": ",",                   // the decimal mark, as in 2,4
    "text": { }
}
```

Two more can be added when they are needed:

| Field | What it is |
|---|---|
| `packages` | Fonts or other programs that the language needs, such as `["noto-fonts-cjk"]` for Japanese. The set-up offers to install them |
| `console` | `false` if Linux's text console can't show the language's letters. The set-up is then in English there |

For questions in the terminal, `hint_yes` (`"[Y/n]"`) and `hint_no` (`"[y/N]"`) decide which letters mean yes and no in your language. `y` and `n` always
work too.

## For developers: add a text

Give the text a name, called a key, and add it to `en.json` and to every other language. The test above fails if one is missing.

```rust
words.t("on_wrote", &[("when", when.into()), ("who", who.into())])
```

In Python, write the pill's name first: `pill.t("pythonExample.disks")` finds `disks` in the pill's own files.

A pill of your own that isn't part of ostrobar only needs `en.json`. A text that is missing in another language is shown in English.

- Keys are short and say what the text is.
- Never put sentences together from pieces. Use `{name}` for what changes, since the word order differs between languages.
- For a number, use `{count}`, so that each language can choose its form.

⚙ uses some keys to describe a pill. They are in the pill's own files:

| Key | What it is |
|---|---|
| `pill_name` | The pill's name |
| `description` | What it does, in a sentence or two |
| `setting.<name>` | The name of a setting |
| `setting.<name>.note` | What the setting does |
| `setting.<name>.option.<value>` | The name of one of its choices |
| `setting.<name>.option.<value>.note` | What that choice does, if it needs explaining |
| `setting.<name>.own.note` | What the user should know about [providers of their own](../docs/reference/providers.md), if the setting chooses the provider |
| `config.extra.<id>` | What something under `extras` does |
| `config.serviceText` | What the pill does in the background |
| `key_<action>` | The name of a shortcut. Capitals become `_` and a small letter, so `replyAll` is `key_reply_all` |

In `<value>`, write `_` for everything but letters from a to z, digits and `_`. For an empty value, write `empty`.
