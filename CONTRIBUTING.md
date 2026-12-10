# Contributing

## Reporting a bug

1. Look in the log first: `qs log -p ~/.config/quickshell/ostrobar`. A mistake in your
   `config.json` or a theme file is named there, with the line.
2. Run `python3 commands/report.py`. It gathers what a report needs: the versions (ostrobar,
   Quickshell, Hyprland, Python), your theme, language and pills, missing packages, the config's
   problems, and the log's warnings and errors. Read it through before you post it.
3. Open an issue with the report, and:
   - what you did, what you expected, and what happened instead
   - whether it happens every time, and since when (an update?)
   - a screenshot, if it's something you see

## A pill of your own

[Make a pill](docs/how-to/make-a-pill.md) shows how a pill is built, step by step. Before
you send one:

- **It stands alone**: everything in `pills/<name>/`, nothing from another pill's folder
  ([Before you're done](docs/how-to/make-a-pill.md#before-youre-done) has the rules).
- **Its text** goes through `Language.t("…")`, in English, with the Swedish added to `languages/sv.json`
  (or left out: `python3 devtools/language-check.py` lists what's missing, and someone can fill it in).
- **What it needs** is in its `<Name>Config.json` `"dependencies"` (Arch package names);
  `python3 commands/check.py --all` checks them.
- **No secrets** in files or on command lines: a password or key goes to the keyring (the Secret
  Service), and the log never shows what a mail, message or notification says.
- **It works** in a light and a dark theme, with the ⚙ sizes at both ends, and with the
  keyboard (Super+B). [tests](tests/README.md) has the tools for trying it out.

Then open a pull request: one pill (or one fix) per pull request, with a screenshot of the pill
and its card.

## Forks

You're welcome to fork ostrobar (see the licence below). One thing to change if you distribute a
modified version: [`elements/identity.json`](elements/identity.json). It's who the bar is to the
outside services it asks (departures from Entur and Transitous, the weather from MET Norway): their
terms want every app to name itself and give a page where its makers can be reached, sent with
each request. Put your own name and page there, so questions about your version reach you. Left
without a page, the services that ask for one stay off. `OSTROBAR_CONTACT` in the environment
stands in for the page (for a test).

## Licence

What you contribute is under the MIT licence, the same as the rest ([LICENSE](LICENSE)).
