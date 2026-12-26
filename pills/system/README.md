# System (`system`)

Shows how busy the processor is and how much memory is used.

The processor's number turns yellow at 90 % or 75 °C, and red at 85 °C.

## Use it

Click the pill to see:

- the last two minutes as graphs
- each processor core, and the graphics card
- temperatures
- the five programs that use the processor most. Here, 100 % is one whole core, so a program can use more than that
- how much the bar and its pills use

`ostrobar system get` shows the numbers in a terminal.

## Settings

Change these under ⚙ → **Pills**. In `config.json`, write `{ "system": { "show": ["cpu", "temp"] } }` instead of `"system"` [in your `bar`](../../docs/reference/config.md#the-pills-on-the-bar).

| Setting | Default | What it does |
|---|---|---|
| `show` | `["cpu", "ram"]` | What is shown on the bar, in this order: `"cpu"`, `"ram"` and `"temp"` |
| `updateEverySeconds` | `2` | Seconds between updates (1 to 60) |

Celsius or Fahrenheit is chosen for the whole bar: [temperatures](../../docs/how-to/dates-and-units.md).

## What it needs

- For an NVIDIA graphics card: `nvidia-utils`. For other graphics cards, only the load is shown, and only if the system reports it
- For the processor's temperature: one of the sensors `k10temp`, `coretemp` or `zenpower`. Most computers have one
