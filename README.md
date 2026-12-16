# ostrobar in Rust

A status bar for Wayland where every pill (widget) is a program of its own, in any language. The
successor to [ostrobar](https://github.com/ostropunk/ostrobar), without Quickshell and QML.

**It's at its beginning: there's no bar to run yet.** What's here is the protocol, which the bar and
the pills will speak, and the part that reads the config, the themes and the languages:

- [The protocol](docs/reference/protocol.md): every message and element
- [Decisions](docs/explanation/decisions.md): why it's made this way
- [Developing](docs/developing.md): the rules, the files and how to test

MIT ([LICENSE](LICENSE)); what comes from others: [THIRD-PARTY.md](THIRD-PARTY.md).
