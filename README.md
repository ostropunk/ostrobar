# ostrobar in Rust

A status bar for Wayland where every pill (widget) is a program of its own, in any language. The
successor to [ostrobar](https://github.com/ostropunk/ostrobar), without Quickshell and QML.

**It's at its beginning: there's a bar, with your boxes in it, but only an example pill.** The pills that
have no program yet show their name. Cards open, with the mouse or the keyboard; the rest is to come.

- [The protocol](docs/reference/protocol.md): every message and element
- [Commands](docs/reference/commands.md): what the bar can be told from outside
- [Decisions](docs/explanation/decisions.md): why it's made this way
- [Developing](docs/developing.md): the rules, the files and how to test

MIT ([LICENSE](LICENSE)); what comes from others: [THIRD-PARTY.md](THIRD-PARTY.md).
