# devtools

For working on ostrobar, not for using it ([docs/developing.md](../docs/developing.md)):

- `docs.py`: the generated parts of the docs (`--check`: what's out of date)
- `catalog.py`: `pills/catalog.json`, every pill there is, for installs that hold only the ones they use; run it after adding or changing a pill (`--check`: out of date?)
- `lang-check.py`: what each language file is missing
- `contrast.py`: how readable each theme is
- `check-pill.py <pill>`: how a pill does with the keyboard and a screen reader
- `demo/`: records the demo video

The tests are in [tests/](../tests/README.md).
