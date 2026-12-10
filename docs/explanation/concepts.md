# Concepts

What the parts of ostrobar are, and why they're made the way they are. For doing something, see
[the how-to guides](../how-to/); for every option, [the reference](../reference/).

## Pills and boxes

The bar is made of **pills**: small, standalone widgets, each doing one thing (the weather, the
mail, the music playing). Some are plain buttons: a workspace, a tray icon, Signal's window. The
others open something.

Pills sit in rounded **boxes**. A pill alone gets a box of its own; pills that belong together
(the date and the time, the messages) share one, which reads as one piece on the bar. The bar has
three rows of boxes, left, centre and right, and your config says which pills go where. Boxes
are only how pills are grouped: any pill can go in any box, in any order.

A pill with nothing to show (an empty tray, no window title, no updates) steps out of the bar
until it has something.

## Peeks, cards and panels

A pill shows a little in the bar, and more when you ask:

- **Hover** it, and after a moment its **peek** opens: a quick look (the forecast, the newest
  mail). Move away and it closes.
- **Click** it, and what opens stays (**pinned**), sometimes a bigger view (the mail client, the
  calendar with its agenda). It stays while you move around, until Esc, a click outside, or a
  click on the pill.

Only one thing is open at a time, and while one is pinned, hovering the others opens nothing: the
bar never opens things you didn't ask for while you're busy with one.

What opens is drawn one of two ways:

- A **card** grows out of the whole box. The box's other pills become tabs along the card's top,
  so you can switch between them without going back to the bar.
- A **panel** hangs under the bar, joined to its pill by a **bridge**: for bigger views, and where
  a card would cover too much of the bar.

Some pills **morph**: the card grows out of that one pill rather than out of the whole box, and
the pill itself turns into it. The music pill does: its cover grows from the 16 px picture in the
pill into the card's.

## Edges and monitors

Each monitor has its own bar, on its top or bottom edge; cards, panels and popups always open
away from the edge. A monitor can have bars on both edges at once, or none. Commands and keybinds
act on the bar of the monitor you're on.

Whatever the number of bars, it's **one program**: the pills' data is loaded once and shared by
every bar, and each bar only draws it.

## Pills stand alone

A pill needs only the bar itself (its building blocks, the theme, the languages), never another
pill. When one uses another's features (the departure board's reminder becomes an alarm in the clock,
the calendar asks when to leave), it goes through **Share**: it sends to whoever takes that kind of
thing, or asks a question any pill may answer, without naming a pill. Nothing is offered when no
such pill is on the bar. So any pill can be left out, and a pill you make, or download, can go
anywhere.

A pill lives in a folder named after it, which holds everything it is: its code, its settings with their defaults, what it needs
installed, its own look, its README.

## Your config and the defaults

The bar's own `config.default.json` holds every setting with its default, explained. Your
`config.json` holds only what you want different, and goes over it. So an update can bring new
settings and better defaults without touching your choices, and your file stays short enough to
read.

When the bar or the install helper changes your file (⚙, an app installed), it changes only the
entry in question, as text: your comments, order and spacing stay. A mistake in the file never
takes the bar down: it keeps running on the last version that worked, and a ⚠ says what's wrong.

## One theme for everything

A **theme** is a palette and what each colour is for. The bar paints only with those names:
surfaces, text, hues for telling things apart, and **roles** for meanings (accent, warning,
error). So every pill follows every theme, and a theme can move a meaning (what's an error) without
repainting the weather.

The theme also reaches the rest of the desktop: the terminal, GTK and Qt apps, browsers, the lock
screen, the wallpaper. Each app reads a file the bar writes for it, through a line in its own config;
take the line out, or switch it off, and the app has its own look again. **Automations** can switch the
theme, a night light and do not disturb by themselves: by the time, the sun, the season or the
weather.

How these work inside: [the architecture](architecture.md).
