# ostrobar, for coding agents

A status bar for Hyprland, in Rust. The bar is one program and each pill (widget) is another. They send each other lines of JSON.

This page is short on purpose. It says where things are written, and what goes wrong most often.

## Read first

| Before you | Read |
|---|---|
| change any code | [The rules](docs/developing.md#the-rules). They apply to you too |
| look for something | [Where things are in the code](docs/developing/files.md) |
| test | [Tests](docs/developing/tests.md) |
| make or change a pill | [The protocol](docs/reference/protocol.md), and the examples in `pills/example` and `pills/pythonExample` |
| undo something that looks odd | [Decisions](docs/explanation/decisions.md). Don't undo one without asking |
| open a pull request | [Contributing](CONTRIBUTING.md) |

## Be careful with the user's computer

The person you work for may be using ostrobar right now.

- **Never run `tests/vm/*.sh` outside a virtual machine.** They stop the bar, move the mouse and press keys.
- **Ask before you start the bar or `ostrobar-theming`.** They use the person's own settings, and change the look of other apps and Hyprland's config.
- **Don't touch** `~/.config/ostrobar`, `~/.local/state/ostrobar`, the keyring or real accounts. Tests use made-up data and stand-ins.
- **Don't install anything or use `sudo`** without asking.

## Commands

```sh
cargo build -p ostrobar-weather    # one pill. The bar's package is ostrobar-bar
cargo test -p ostrobar-weather     # its tests
```

Before each commit, all of these must pass. None of them needs a running bar:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## What is missed most often

- **A pill stands alone.** It never uses another pill's code, files or state, and ours use nothing that other people's pills can't.
- **The bar never waits for a pill, and never trusts what one sends.**
- **No fixed colours or sizes.** Use the theme's names of colours, and steps for spaces.
- **Look in the kit, `crates/pill`, before you write something new.** If two pills need it, it belongs there.
- **A fix has a test that fails without it.** Try the test on the old code too.
- **What reads input from outside has a fuzz test.** [How to add one](docs/developing/tests.md#tests-that-run-anywhere).
- **Every text a user can see is in every language**, in `languages/` or the pill's own `languages/`.
- **A new crate must have a free licence and be in `THIRD-PARTY.md`.** Prefer to do without one.
- **The documentation changes together with the code.** Write whole sentences with everyday words.
- **Only made-up names, places and addresses** in code, tests, examples, pictures and commit messages. Check that nothing from the person's own
  settings has slipped in.

## When you are done

- Read through your whole change once more, and remove what isn't needed.
- Say what you have tested and how, and what you haven't. If something could only be seen in a running bar and you couldn't run one, say so.
- Keep to what was asked. Mention other faults that you find, but don't fix them in the same change.
