# Dates, times and temperatures

Click ⚙ and choose **Date and time**. There you choose how the clock and the date look, and which day a week starts on. Each choice shows an
example.

A choice with a star is the usual one in your language. If you pick it, the bar keeps following your language, also when you change to another.

Celsius or Fahrenheit is under ⚙ → **Units**.

## In the settings file

You can also write your choices in `~/.config/ostrobar/config.json`:

```json
{
    "dateTime": { "clock": "12h", "date": "long", "weekStart": "sunday", "weekNumbers": false },
    "units": { "temperature": "fahrenheit" }
}
```

| Setting | Choices |
|---|---|
| `clock` | `24h` or `12h` |
| `date` | See below |
| `weekStart` | `monday`, `sunday` or `saturday` |
| `weekNumbers` | `true` or `false`: whether the calendar shows them |
| `temperature` | `celsius` or `fahrenheit` |

Leave a setting out to follow your language. There are two exceptions. Without a choice, the date is written as `iso`, and the week numbers are shown.

| `date` | Example |
|---|---|
| `iso` | 2026-11-25 |
| `dmy` | 25/11/2026 |
| `mdy` | 11/25/2026 |
| `dots` | 25.11.2026 |
| `long` | 25 Nov 2026 |
| `language` | The short date in your language |

## Make your own date format

Instead of one of the names above, you can write a pattern. `dddd d MMMM` becomes "Wednesday 25 November".

| Write | To get |
|---|---|
| `d`, `dd` | The day: 5, 05 |
| `ddd`, `dddd` | The weekday: Thu, Thursday |
| `M`, `MM` | The month as a number: 3, 03 |
| `MMM`, `MMMM` | The month's name: Mar, March |
| `yy`, `yyyy` | The year: 26, 2026 |

Put other words between `'` signs, so that their letters aren't read as part of the pattern: `d 'de' MMMM`.

The bar leaves the year out where there is little room.

## A different format for one pill

Write the setting on the pill itself, where it is listed in your bar. This example shows only the clock. Keep your other pills in the list:

```json
{ "bar": { "center": [{ "clock": { "dateTime": { "clock": "12h" } } }] } }
```

`units` works in the same way.
