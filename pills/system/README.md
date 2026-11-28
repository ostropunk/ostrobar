# system

CPU and RAM use; yellow or red when the CPU is busy or hot.

## Using it

- Temperatures in °C or °F: `"units"` in your config ([units](../../docs/reference/config.md#units)).
- **Hover**: a CPU graph and per-core bars, temperature, RAM and swap, the GPU, disk temperatures, the top processes, and what the bar itself uses.

## Settings

<!-- generated: settings -->
| Setting | Default | |
|---|---|---|
| `show` | `["cpu", "ram"]` | in the bar: any of "cpu", "ram", "temp", in that order |
| `interval` | `2` | seconds between readings |

In your `config.json`: `{ "system": { "<setting>": … } }`.
<!-- /generated -->

## Commands

`qs -p ~/.config/quickshell/ostrobar ipc call <command>`, on the focused monitor's bar.

| Command | |
|---|---|
| `system get` | the readings |

## Requirements

<!-- generated: requirements -->
Packages (Arch): `procps-ng`.

`python3 commands/check.py` says what's missing.
<!-- /generated -->

Optional: `nvidia-utils` (nvidia-smi), for an NVIDIA GPU.

## How it works

`System.qml` reads `/proc/stat`, `/proc/meminfo` and the CPU's hwmon (found by name: k10temp, coretemp, zenpower) as files, without starting processes. Only while a card is open: per-core use, NVMe and GPU temperatures, `nvidia-smi` (one process; else the kernel's `gpu_busy_percent`), `top` every other reading, `/proc/self` for the bar; the graphs paint only then. Its cost: [resources](../../docs/reference/resources.md).
