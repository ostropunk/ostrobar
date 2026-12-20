# ostrobar

A status bar for Wayland, in Rust. It takes over from the one in QML on Quickshell. The bar is one process and
each pill (widget) a program of its own; they talk in JSON lines.

**The rules are in [docs/developing.md](docs/developing.md#the-rules).** Read that file before changing
code; this one only points there. Why things are as they are:
[docs/explanation/decisions.md](docs/explanation/decisions.md): don't undo a decision without asking.
What the bar and a pill say to each other: [docs/reference/protocol.md](docs/reference/protocol.md).

The ones most often missed:

- A pill stands alone: never another pill's crate, files or state. Ours use nothing others can't.
- Nothing visible is a bare number or a fixed colour: steps and colour roles.
- A fix goes where every pill gets it, with a test that fails if it comes back.
- The bar never waits for a pill, and never trusts what one sends.
- The docs change with the code, each kind in its place.
- Look in the kit before writing something new.

**Before committing:** `/simplify` on the change, then `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
