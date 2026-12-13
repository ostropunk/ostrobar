# Decisions

The choices that shape ostrobar, each with why, so they aren't argued again by accident. A new
lasting decision gets a line here when it's made; the rules that follow from them are in
[developing.md](../developing.md#the-rules).

## The bar and your files

- **The program is a git clone, everything of yours is outside it** (2026-11-22). The clone sits in
  `~/.config/quickshell/ostrobar` and is never edited by hand; your `config.json` (and later your own
  pills and themes) live in `~/.config/ostrobar/`. So an update never meets your changes, and your
  dotfiles hold only what's yours.
- **`config.default.json` is never written; your `config.json` holds only what you change** (2026-11-22).
  The bar reads yours over the defaults, keeps the last good one, and tells you what's wrong in yours
  (the ⚠ pill) instead of failing.
- **A user install holds only what it uses** (2026-12-01): the core always; a pill's folder only while
  a layout names it (gone at the next start after it's taken off, never while it's on). Docs, tests and
  devtools only with `--docs` / `--dev`. Packages the installer put there for a pill are offered for
  removal once, never ones that were there before. A pill's translations go with its folder
  (`pills/<name>/languages/`); the bar's own words are in `languages/`.
- **The bar offers its updates, it never takes them by itself** (2026-12-04): a check twice a day
  (not every few seconds: set and forget), each new version told once, put in only on Update, and
  only as a fast-forward: changes or commits of your own in its folder are never overwritten.
- **Changed files restart the bar** (2026-12-03, `"reload": "restart"`): Quickshell's own watcher
  missed files git wrote as new ones, and its reload popup could leave the bar's IPC stuck. A restart is
  always whole. Hot reload stays as a developer's choice (`"reload": "hot"`).

## How it's built

- **Names are words, not abbreviations** (2026-12-10): files, types and singletons are named so a
  person reads what they are: `Language` (was `L`), `Accessibility` (`A11y`), `OnScreenIndicator`
  (`Osd`), `CardNavigation.js` (`CardNav.js`), `language.py` (`lang.py`). Keys in config.json and the
  language files keep their names (they're yours, and in every language).
- **A pill stands alone** (2026-11-21): only the bar, `elements/`, `themes/` and `languages/`; pills
  reach each other through Share, and work without each other. A pill can then be added,
  removed or downloaded on its own.
- **Your keys in one file of their own** (2026-12-10, built 2026-12-13): `~/.config/ostrobar/keys.json`,
  whole and readable, made from a preset (arrows, vim) and then yours: an update only adds new
  actions. Actions are directions on the screen (`bar.left`…), not "along the bar": the bar works
  out what each means on its edge, so one file serves every edge. One checker (`keys.py`) for the
  bar's ⚠, `ostrobar keys check` and the installer. The singleton is `KeyMap`, not `Keys`: that's
  QtQuick's attached `Keys.onPressed`.
  The bar owns its Hyprland binds (user, 2026-12-13): they're in `keys.json` too (`"hyprland"`), and
  the bar writes them into a file of its own that `hyprland.lua` loads with one line. That line is
  the only change to `hyprland.lua`, and moving a bind out of it (its line commented out) is asked,
  one at a time. A key `hyprland.lua` binds itself is left out of that file, so one key never runs
  two binds. Hyprland lists a Lua bind's command only as a number, so its binds are read from
  `hyprland.lua`'s text.
- **What the bar needs of the compositor goes through one element** (`elements/Compositor.qml`,
  2026-12-04), so another compositor is one adapter, not a search through the code.
- **Fix it for every pill, with a test** (2026-11-27): one fix in the framework instead of one per
  pill, and a check that fails if it comes back. Text too: fallback fonts and any script.
- **Panel or card is a setting, not the pill's code** (2026-11-27): every card pill works both ways.
- **A side bar shows glyphs, not text** (2026-12-10, built 2026-12-12): a bar a few characters wide
  can't read text well, so at rest each pill there is its glyph alone (the icon font's characters and
  Unicode's symbols, which every theme's icons are). Text stays where it's what you look
  for, a setting per pill ("text on a side bar", `sideText`): on for the clock, weather, departures
  and workspaces (else every workspace is the same ◯). Text that doesn't fit the rows leaves the glyph
  instead of scrolling; a pill with no glyph shows its name's first letter. The whole pill comes by
  folding it out sideways over the screen on hover or with the keyboard on it, laid out as on a top
  bar, its place on the bar kept (2026-12-13). Resting on the tab only folds it out: the peek opens
  by moving onto the fold, away from the bar, or with the arrow into the screen, so passing along
  the bar doesn't open a card at every pill. Counts become badges on the glyph's corner (`Badge`, an element: the
  bell's dot is one too), as the lock key's lock sits on its keycap. The calendar's glyph is a page
  with the day of the month on it (the day is what it's looked at for); folded out, the full date and
  the next event. A card opens beside the bar at its own pill, not round the box: its top at the
  pill's top (growing down) in the first and middle sections, its bottom at the pill's bottom
  (growing up) in the last, so it starts where you looked; near the screen's end it rests against
  it at its own size (2026-12-13).
- **A settings form shows only what applies** (2026-12-11): one setting per row, its name on the
  left; one choice of several is a drop-down, several at once are chips; a choice shows the inputs
  it needs and hides the rest (When "when it's dark" shows how long before or after sunset, not a
  clock time); an action you can leave out is a row with its own on / off, its input shown while on.
  Each row reads on its own: no codes to type where a choice will do.
- **Wait for the event, not for a while** (2026-11-26): timers only for what's about time; a guessed
  delay works on one machine only.
- **Alarms and timers are systemd timers** (2026-11-21): they fire even with the bar stopped, and
  survive a restart.
- **The keyring through one element** (`elements/scripts/secretservice.py`, 2026-12-02): a locked
  keyring once left a lookup waiting for good.
- **Text by key, in the pill's own files** (2026-12-10): `Language.t("mail.card.title")`, translated in
  `pills/mail/languages/<code>.json`; the bar is only the engine (`elements/Language.qml`, and
  `elements/scripts/language.py` for Python, which find a text the same way). Before, the English was
  the key and every pill's words were in the bar's files: one word was one translation for every
  pill, and a pill didn't take its words along. Keys keep pills apart (a pill asks only for its own
  and the bar's), tell apart the same English meaning two things, and keep the translations when
  the English is reworded; `language-check` notes which English each was made from, so a reworded one
  is looked at again. Plain JSON with `{name}` values and CLDR plural forms: both QML and Python
  read it as it is, with no build step (gettext, Qt's `.qm` and Fluent each need tools or a parser).
  The English-as-key way is gone, not kept beside it: a text that isn't a key shows as it is, and
  `language-check` faults a call given one.

## Sharing between pills and the system

- **A parcel in a standard format** (2026-12-02): a place is a `geo:` URI (RFC 5870), then
  `text/plain`, `text/uri-list`; later iCalendar and GPX. The bar never parses a parcel; senders pack,
  receivers check. A receiver gives back a receipt, so the sender can later ask about or withdraw it.
- **Nothing from outside acts by itself**: an incoming parcel is shown or asked about, never acted on.
- **System standards at the edges**: the map is the system's `geo:` handler, phones through KDE Connect,
  `xdg-open` for the rest, geoclue for where you are. `Share.qml` only where no system standard
  exists (pill to pill inside the bar).

## Outside services

- **Free, keyless, swappable providers** (2026-11-21): weather, departures, map tiles, search and
  routing are each a provider chosen in `config.json`, behind the same JSON shape. Keys, where a
  provider needs one, go to the keyring, never into config.
- **Each service's terms are kept**: an identifying User-Agent with a contact page
  (`elements/identity.json`), attribution shown, rate limits (Nominatim 1 request/s, no
  search-as-you-type there), no personal data in requests. Services that require a contact page stay
  off without one.
- **Nothing leaves but the request** (2026-12-05): the bar has no server, account, analytics or crash
  reporting of its own. Your places live in the keyring (plain text in config.json only without one);
  exact places may go to a service you chose, your home rounded to 200 m if you ask. Every server
  the code contacts is named in [privacy.md](../reference/privacy.md), checked by a test.
- **Dark maps are darkened OSM tiles** (2026-12-02, a shader): the dark basemaps that looked right
  started requiring an API key.
- **The map in the theme's colours is vector tiles, recoloured on your computer** (2026-12-05):
  MapLibre (BSD-2, in Arch's repos) draws OpenFreeMap's tiles (free, no key) with its style, fetched
  and given the theme's colours by layer kind on the computer; the style isn't shipped with the bar.
  A shader alone only tints pictures and never matches a theme. Without MapLibre the darkened OSM
  tiles above stay; the other layers are always their makers' pictures.

## Accessibility

- **The bar and its own pills support it; nobody else's pill is refused for it** (2026-11-27). Most
  of it comes free from the elements; the tools report, they don't gate.
- **A state is never told by colour alone, and motion can be turned off** (2026-11-26).

- **Pills reach each other only through Share, by type and question, never by name** (2026-12-05):
  a pill sends to whoever takes a type (the person picks) or asks a question any pill may answer
  (`leave-by`); the bar's own parts (the automations) do the same, and there are no hooks. The **sender makes the id** (its name and a hash of its key): sending twice is one thing,
  the id can be made again after a restart without keeping it, and the receivers' files don't say
  what it was. The receiver keeps its ids beside what it made (`Share.ledger`, in its own state file).
- **A pill is its backend and its view; the backend can run alone** (2026-12-06): config.json's
  `"services"` adds a pill as background services only (its alarms, its answers, its OSD), with nothing
  shown. Better than a hidden bar: no pill is made, and the backend reads its own settings, so it is
  the same either way. It works only when asked or when it's time, never polls for a view; a receiver
  that opens its pill is offered only while the pill is on a bar. The backend stays in the pill's
  folder (not in `elements/`), so a pill is still added, removed or downloaded on its own.

## Docs and project

- **Docs by kind** ([Diátaxis](https://diataxis.fr)): tutorials, how-to, reference, explanation; what
  something does and how apart from its specs (memory, packages, versions).
- **Only what may be redistributed** comes in from elsewhere, with its licence in `THIRD-PARTY.md`.
