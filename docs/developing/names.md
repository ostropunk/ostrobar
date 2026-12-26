# Names in the code

A good name saves everyone who reads the code from looking things up. This is the test for each name: **someone who sees only the name, where it is used, can
say what it is or does.**

## The rules

- **A function's name says what it does, and to what**: `save_draft`, not `keep`. If it returns something, the name says what: `next_wake`.
- **A yes or no starts with `is_`, `has_`, `can_` or another verb like them**, such as `needs_` and `allows_`. Asking never changes anything.
- **A function that both changes and returns something is named after the change**: `take_due_reminders`.
- **A constant says what it limits, and its unit** if the type doesn't: `SEARCH_DELAY_MS`. So does a setting for a time or a
  distance: `snoozeMinutes`.
- **A type says what it is**: `WorkResult`, not `Done`.
- **A variable says what it holds**: `reminder`, not `one`, and `events`, not `all`. This is also true in short closures. Only what every programmer
  reads at once is short: `x` and `y`, `i` for a counter, and `e` for an error.
- **No metaphors.**

The test `crates/core/tests/rules.rs` refuses some words that say too little, such as `stuff` and `whose`.

## One thing, one word

| For | The word |
|---|---|
| Write to disk | `save` |
| Have in memory for a while | `cached` |
| What comes back from another thread | `WorkResult`, `handle_result` |
| A command from outside | `run_command` |
| The text that answers `status` | `status_text` |
| What a screen reader says at once | `announce` |
| A notification on the desktop | `notify` |
| What a view is drawn from | `ViewData` |
| Work that is going on | `is_loading`, `is_saving` |
| When something happens next | a name that ends with `_at` |
| One pill in a row of `config.json`, with its settings | `entry` |
| The same settings where the pill runs, on any number of screens | `instance` |
| Where a service's data comes from | `provider` |
| Something that is wrong | `problem`, or a type that ends with `Error` |
| Something in a pill that takes what others send, or answers questions | `receiver` |
| Where on earth the bar or the user's home is | `location` |
| Another place on a map, such as a stop | `place` |
| Where on the bar something is | the protocol's `Place`, and `box_position` for a box |
| What a view is made of | `element` |
| An element that shows how full something is | `meter`. A `bar` is always ostrobar's |
| Mails or messages that belong together | `conversation`. A `thread` is always the operating system's |
| The bell's switch | `do_not_disturb` |
| What is under the mouse on the screen | `cursor` |

## Names that others see

These have to say what they are too, but a new name for one of them breaks something that a user has written or saved:

- messages between the bar and the pills
- settings in `config.json`, commands, shortcuts and the ids of texts
- fields of types that are saved in a file or sent as JSON. The type itself can be renamed.

So choose them well the first time. If one must have a new name, change it everywhere at once, without reading the old name too. List it in the
[changelog](../../CHANGELOG.md), so that users know what to change.
