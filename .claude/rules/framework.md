---
paths:
  - "elements/**"
  - "Bar.qml"
  - "shell.qml"
---

# Working on the framework

Every pill depends on what's here, so:

- A change here reaches every pill: compare screenshots before and after (`tests/shots.sh`,
  `tests/compare.sh`), and run `tests/hotreload_test.sh` in the VM.
- Compositor-specific calls only in `elements/Compositor.qml` and its adapters in `elements/compositor/`.
- Renaming a singleton's properties (`Theme`, `Config`, a backend) needs a full restart, not a reload.
  A `.js` library (`.pragma library`) is kept across reloads too.
- React to the event (a property change, `Connections`), not to a timer guessing how long it takes.
- No `FolderListModel` (≈5 MB each); list folders like `elements/Catalog.qml` does.
- The full list of pitfalls: [developing.md, Pitfalls](../../docs/developing.md#pitfalls); the
  building blocks: [framework.md](../../docs/reference/framework.md), which changes with them.
