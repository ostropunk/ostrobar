# Dates, times and temperatures your way

⚙ → **Date and time** has it all: the clock, the date, and the week. Each choice is shown as it would look now. One with a star is
what your language has: choose it and nothing is written, so it follows when you change the language.

In `~/.config/ostrobar/config.json` it's `"dateTime"`:

```json
{ "dateTime": { "clock": "12h", "date": "long", "weekStart": "sunday", "weekNumbers": false } }
```

| | |
|---|---|
| `clock` | `24h` or `12h`. Empty: as the language has it |
| `date` | `iso` (2026-11-25, also when it's empty), `dmy` (25/11/2026), `mdy` (11/25/2026), `dots` (25.11.2026), `long` (25 Nov 2026), `language` (its own short date), or a pattern of your own |
| `weekStart` | `monday`, `sunday` or `saturday`. Empty: as the language has it |
| `weekNumbers` | `true` or `false`: for the calendar |

## A pattern of your own

| | Day | Month | Year |
|---|---|---|---|
| A number | `d` 5, `dd` 05 | `M` 3, `MM` 03 | `yy` 26, `yyyy` 2026 |
| A name | `ddd` Thu, `dddd` Thursday | `MMM` Mar, `MMMM` March | |

Anything else is shown as it is; letters that would be read go within `'`: `d 'de' MMMM`. Where there's little room the year is
left out.

## Temperatures

⚙ → Units, or in `config.json`:

`"units": { "temperature": "fahrenheit" }`, or `"celsius"`. Empty: as your language's country has it.

## Only one pill

Give it its own, where it is in your bar. What it leaves out is as for the others:

```json
{ "bar": { "center": [{ "clock": { "dateTime": { "clock": "12h" } } }] } }
```
