# devtools

For working on ostrobar, not for using it ([docs/developing.md](../docs/developing.md)):

- `docs.py`: the generated parts of the docs (`--check`: what's out of date)
- `catalog.py`: `pills/catalog.json`, every pill there is, for installs that hold only the ones they use; run it after adding or changing a pill (`--check`: out of date?)
- `language-check.py`: what each language file is missing
- `contrast.py`: how readable each theme is
- `logo.py`: the logo, `docs/images/logo/` (an SVG for every theme) and the text `commands/fetch.py`
  prints on its pill; run it after adding or changing a theme (`--check`: out of date?)
- `restarts.sh`: the bar's starts and restarts, and why, and crashes (config `"logRestarts": true` writes the log; `--crashes`, `-f`)
- `check-pill.py <pill>`: how a pill does with the keyboard and a screen reader
- `demo/`: records the demo video

The tests are in [tests/](../tests/README.md).
