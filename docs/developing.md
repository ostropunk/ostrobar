# Developing ostrobar

This page is for those who want to change the bar or make a pill.

- [How it fits together](#how-it-fits-together)
- [Run it from the source](#run-it-from-the-source)
- [Make a pill](#make-a-pill)
- [The rules](#the-rules)
- [Before you commit](#before-you-commit)

More pages:

- [Where things are in the code](developing/files.md)
- [Tests](developing/tests.md)
- [Names in the code](developing/names.md)
- [What others may see](developing/captures.md): how the bar, popups and apps are hidden in captures
- [The prompter](developing/prompter.md): why it is a program of its own, and how it is hidden in captures
- [The scene](developing/scene.md): captures that show only what the user chooses
- [The protocol](reference/protocol.md): the messages between the bar and a pill
- [Sharing between pills](reference/sharing.md): how pills send things to each other
- [Write for a screen reader](how-to/write-for-a-screen-reader.md)
- [Decisions](explanation/decisions.md): why things are the way they are

## How it fits together

The bar is one program and each pill is another. The bar starts the pills, and they send each other lines of JSON.

- **A pill** knows things: the weather, the time, your mail. It tells the bar what to show, such as a text, a button or a list.
- **The bar** draws it. It takes care of the theme, the mouse, the keyboard and the screen reader, so every pill works in the same way.
- **Pills never talk directly to each other.** They send things through the bar. This is called [Share](reference/sharing.md).

Some words that you will meet:

| Word | What it means |
|---|---|
| Tab | What a pill shows on the bar |
| Peek | The small card that opens when the cursor rests on the pill |
| Full card | The larger card that opens on a click. It is **pinned**, which means that it stays open |
| Box, pillbox | One or more pills with the same background on the bar |
| Card, panel | A card grows out of the bar. A panel opens a little below it |
| View | A description of what to show, in JSON |
| Element | A part of a view, such as a text or a button |
| Instance | A pill that is on the bar twice with different settings has two instances, but is still one program |
| Service | A pill that runs without being shown on the bar |
| The kit | `crates/pill`: ready-made code for pills in Rust |

## Run it from the source

You need Rust, GTK 4 and gtk4-layer-shell. [The install script](../install.sh) lists the packages for each system.

```sh
cargo build                     # the bar and all pills
cargo run -p ostrobar-bar       # start the bar
```

It uses your own settings. To try it with others, set `XDG_CONFIG_HOME` and `XDG_STATE_HOME` to other folders. Messages are written in the terminal.

To see it on your desktop next to the bar you already use:

```sh
bash tests/show.sh DP-1 5           # test pills, on screen DP-1, workspace 5
bash tests/show.sh DP-1 5 60 mine   # your own pills, for 60 seconds
```

With `mine`, pills that use your accounts are left out. With `alone` instead, your own bar is closed meanwhile, and only mail and power are left out.

## Make a pill

Copy one of the examples:

- [Python](../pills/pythonExample/pill.py), for something small. It uses [the simple form](reference/protocol.md#the-simple-form) of the protocol.
- [Rust](../pills/example), for everything else

A pill has a folder of its own:

| File | What it is |
|---|---|
| `pill` | The program, which must be executable. In Python, `pill.py`, which doesn't have to be |
| `<Name>Config.json` | Its settings and what it needs. ⚙ shows the comments as explanations, if the pill's languages have none |
| `languages/` | Its texts, one file for each [language](../languages/README.md) |
| `README.md` | How to use it |

If you copy an example, change its name everywhere: the folder, `<Name>Config.json`, and the first part of the names of texts, such as `pill.t("pythonExample.disks")`. The bar
helps `pill.py` find the library `ostrobar.py`, so you don't have to copy that.

**A pill of your own** goes in `~/.config/ostrobar/pills/<name>/`. Then add it to your bar under ⚙ → **Pills**.

**A pill for ostrobar** goes in `pills/` in the source. A pill in Rust is found by itself. One in another language needs a line under `exclude` in `Cargo.toml`.

Build only that pill while you work on it:

```sh
cargo build --release -p ostrobar-weather
```

A running bar starts the new version by itself. The bar and the other pills don't have to be built again.

## The rules

### The bar and the pills

- **A pill works alone.** It never uses another pill's code or files, and works even if no other pill is there. It reaches other pills only through Share.
- **Our pills use nothing that other people's pills can't.**
- **The bar never waits for a pill and never trusts one.** Otherwise, one slow or faulty pill could stop the whole bar. It checks everything before drawing it.
- **Only the bar and the prompter may use GTK.** Pills never do. Only an adapter in `crates/compositor` may know about a certain compositor, such as Hyprland.
- **Old and new versions must work together.** If a message or field is unknown, it is ignored. The version number of the protocol only changes when that isn't
  enough.
- **A list doesn't move while its card is open**, so that nobody clicks on the wrong thing. The kit has `keep_order` for this.

### What people see and hear

- **Colours, icons and spaces come from the theme.** Use the names of colours and icons, and steps for spaces. The only fixed colours are those that belong to the
  data, such as a bus line's.
- **Centre text and icons by what you see**, not by the font's line height.
- **Never use colour alone** to show something. Not everyone can tell colours apart.
- **No animations when `reduceMotion` is on.**
- **Everything can be read by a screen reader.**
- **Passwords are never shown, spoken, logged or sent back.** Only a `secretField` may ask for one.
- **The user decides whether something opens as a card or a panel.** A pill only suggests it.
- **Every text can be translated**, and has forms for one and several where there is a number.

### What belongs to the user

- **Be careful with `config.json`.** Never write default values into it, and keep the user's comments and layout.
- **Do nothing that isn't needed.** A pill only fetches things while someone can see it, unless it has to, such as for an alarm.
- **Follow the terms of outside services.** Say who is asking, stay within the limits, and name the source.
- **List everything made by others in `THIRD-PARTY.md`**, with its licence. Only use it if the licence allows us to pass it on.
- **Never use anyone's real details in examples and tests.** Make up names, places and addresses.

### The code

- **Look before you write.** Use the kit, the standard library or a well-known crate. If you solve a common problem in your own way, explain why in
  [decisions](explanation/decisions.md).
- **If two pills need it, put it in the kit.** A fault is then fixed for all pills at once. Add a test that fails if it comes back.
- **Use names that say what things are and do.** [Names in the code](developing/names.md) has the rules and the words we use. A function does one thing.
- **Wait for something to happen, not for some time to pass.** Timers are for things that are about time.
- **No `unwrap`, `panic` or `unsafe`** outside tests. There is [one exception](explanation/decisions.md#the-protocol), in `memory.rs`. Code that is made from the description of
  a Wayland protocol may also have it.
- **Write comments for someone who is new to the code.** Use whole sentences that name the thing they are about. Say what the code can't: why it is done, what a value
  means, what goes wrong otherwise. Don't put a comment in parentheses, and leave it out if the code already says it.
- **Tidy up in a commit of its own**, which doesn't change what the program does.
- **Change the documentation together with the code.**
- **Tell users what is new** in `CHANGELOG.md`, under "Unreleased". Start with a few words in bold. The bar shows them after an update.

### Make a release

A release is a version that `install.sh` downloads, so that people don't have to build the bar.

1. Change `version` in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` follows.
2. In `CHANGELOG.md`, put the version as a heading below `## Unreleased`, such as `## 0.2.0`. The text under it becomes the text of the release.
3. Commit and push. Then push a tag with the same version: `git tag v0.2.0 && git push origin v0.2.0`.

GitHub then builds the bar and makes the release ([release.yml](../.github/workflows/release.yml)). It builds on Debian 13, the oldest system
the bar runs on. A program built there also runs on newer systems, but not the other way round.

### The documentation

- Write whole sentences with everyday words. Start with what most people need, and put exceptions last.
- Explain a new word once, and then use the same word everywhere.
- Keep pages for users apart from pages for developers.
- Follow the four principles of ISO 24495-1, the standard for plain language. Readers get what they need, find it easily, understand it easily and can use it.

| Folder | What goes there |
|---|---|
| `docs/how-to` | How to do something |
| `docs/reference` | Facts to look up. Memory use, versions and packages are only here and in the pills' "What it needs" |
| `docs/explanation` | Why something is the way it is |
| `docs/developing` | For those who change the code |

## Before you commit

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

None of them needs a running bar or a network. If you change a card's fields or buttons, also run `bash tests/fields.sh`. It needs GTK, but shows nothing on your desktop.

GitHub runs all of this on every push. It also tests the install script, the shared parts of the tests for a virtual machine, and that links in comments lead somewhere
([test.yml](../.github/workflows/test.yml)). Once a week it checks if any crate has a known security hole ([audit.yml](../.github/workflows/audit.yml)). If the change can be seen, also [test it in a running bar](developing/tests.md).

If you change how text is drawn, try it with your own font, with a fallback font, and in another script, such as Japanese. Those are where the height goes wrong.
