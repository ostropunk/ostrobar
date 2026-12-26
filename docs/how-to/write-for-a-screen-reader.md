# Write for a screen reader

This page is for those who make a pill.

A screen reader reads the bar aloud to people who can't see it. The bar tells it what each thing is, such as a button or a slider. Your pill gives the words.
Most of the time, the text you show is enough. When it isn't, write what should be said in `spoken`: for an icon without text, a picture, a drawing, or anything
unusual that can be clicked.

In [the simple form](../reference/protocol.md#the-simple-form), only `spoken` can be used. `spokenDetails` and `announce` need the whole protocol.

## How to write it

| Do | Example |
|---|---|
| Put the most important first | "Line 2, 6 minutes", not "Departure: line 2" |
| Say what it does, not what it looks like | "Close", not "X" |
| Use whole words | "minutes", not "min" |

Don't say what kind of thing it is, or its state. The bar adds words such as "button", "on" and "3 of 8" by itself.

**When there is much to say,** put what matters most in `spoken` and the rest in `spokenDetails`: "Line 2, 6 minutes", and then "14:32, platform 3". Those who move
quickly through a list then only hear the first part.

**When something changes** where the keyboard isn't, such as "Nothing found" or "Saved", add `"announce": true` to it. Otherwise nobody hears it. Don't add it to
something that changes all the time, such as a clock. If there is nothing left on the card to read, send the message `announce` instead.

If something is only decoration, write `"spoken": ""`. The screen reader then skips it. Something that can be used always needs words.

## Check it

If something can't be read aloud, the pill still works, but `ostrobar log` says what is missing. See
[what is refused and what is reported](../reference/protocol.md#whats-refused-whats-reported).
