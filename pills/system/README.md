# system

The CPU's and the memory's use. The CPU's number is yellow from 90 % or 75 °C, and red from 85 °C.

Its card has the last two minutes as graphs, each core, the temperatures, the GPU, the five processes that use the CPU most, and what the bar and its
pills use together. A process's CPU is in % of one core.

The readings come from `/proc` and the kernel's sensors. The details are read only while the card is open, and nothing is while the pill isn't seen.

- The CPU's temperature needs the sensor `k10temp`, `coretemp` or `zenpower`; the disks' are those of NVMe disks.
- An NVIDIA GPU needs `nvidia-smi` (`nvidia-utils`). Of others the load is shown, where the kernel tells it.
- °C or °F: `"units"` in `config.json`.

Settings: [SystemConfig.json](SystemConfig.json). Commands: [commands.md](../../docs/reference/commands.md).
