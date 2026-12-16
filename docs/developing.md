# Developing ostrobar

For working on ostrobar itself: the rules the project keeps, where things are, the pitfalls, and
how to test. How it works inside: [the architecture](explanation/architecture.md). Using the bar and making things for it: [the how-to guides](how-to/); every
setting, command and building block: [the reference](reference/).

- [The rules](#the-rules)
- [Files](#files)
- [Pitfalls](#pitfalls)
- [Testing](#testing)
- [The demo video](#the-demo-video)

## The rules

- **Fix it for every pill, and keep it fixed.** A fix to how things look or behave goes where every
  pill gets it, now and later (`elements/`, `CardPill`, `Theme`), not into the one pill where it showed
  up; and it comes with a check in `tests/` that fails if it ever comes back (`layout_test.py`,
  `rowarea_test.py`, `tabrow_test.sh` are such checks). Text included: try fallback fonts, other
  scripts and the user's own font, not only the bar's icons.
- **A pill stands alone.** It needs only the bar itself and what's shared (`elements/`, `themes/`,
  `languages/`), never another pill's files, state or backend. Pills use each other only through
  [Share](reference/framework.md#share), never naming another pill's receiver, and work without the
  other pill. Something two
  pills need goes into `elements/` (`Location.qml`: the weather pill and the automations both use it).
- **What the bar needs of the compositor goes through `elements/Compositor.qml`**: the bar says what
  it needs there, an adapter per compositor does it (`elements/compositor/`, its README says how to
  add one, e.g. for niri). New compositor-specific code goes there, not straight to `hyprctl`.
- **An IPC call that turns something over** (on ⇄ off, playing ⇄ paused) answers the new state, and
  comes with a `set…(bool)` that sets it whatever it was and a `…State` that only reads it:
  `notifs dnd` / `setDnd` / `dndState` is the model. A card's `toggle` (open ⇄ closed) is not one.
- **Settings forms: only what applies, one setting a row.** A drop-down for one choice of several,
  chips for several at once; a choice shows the inputs it needs and hides the rest; an action you
  can leave out gets its own row with an on / off. ⚙ → Automations is the model
  ([decisions](explanation/decisions.md#how-its-built)); in a page, `FormRow` (its name on the left,
  the column as wide as the page's widest name) and `OnOff` in `pills/settings/` make the rows.
- **The user's `config.json` is theirs.** It sits in `~/.config/ostrobar/` and holds only what they
  change; `config.default.json` here holds the defaults and is never written. The code never assumes
  what's in the user's file; the ⚙ card changes single values in it (`Config.setValue`) and keeps
  comments and layout. It says what's set and nothing else: a value taken out goes, and so does an
  object left empty (`setMembers`, `configtext.set_member`). A new setting gets its default (and its explanation) in
  `config.default.json`.
- **Everything visible comes from the theme**: colours as roles where they mean something, hues
  where things are told apart; icons by name; sizes from the theme too: a number of pixels as
  steps: gaps, margins, padding and rows `Theme.space(k)` (k = ½, 1, 1½, 2, 3, 4, 6, 8 units of 4 px),
  controls `Theme.control` (24), cards `Theme.card("XS" … "XL")` (300–1000) or `Theme.cols(k)`, text
  `Theme.fs("small")` (or `Theme.fontSize`, a pill's icon `Theme.iconSize`); `Theme.px(n)` only for what has no step (a dot, an
  icon's box). Never a bare number: the look's `scale` makes everything bigger together. A new colour or icon goes in `themes/base.json`
  so every theme has it.
- **A state is never told by colour alone**: an icon, a word or a number changes with it too
  (offline: the word; a paused timer: ⏸; a failed check: ⚠), so it reads for the colour-blind and
  in the High contrast theme. Colour can come on top.
- **Every animation's length through `Theme.ms()`** (or `Theme.anim`), and anything that moves by
  itself stops with `Theme.reduceMotion`: config.json's `"reduceMotion"` turns them all off.
- **A screen reader can tell what everything is**: a pill sets `accessibleName` (`Language.t("weather.weather")`; it's
  read with what the tab shows), an icon-only `IconButton` a `hint` (`Language.t("music.next")`, `toggleable`
  for on/off ones), a `Slider` an `accessibleName`, a text field `Accessible.name` (its label or
  placeholder) and `Accessible.ignored: !visible`; a name that reads badly aloud gets its own
  (`accessibleValue` "torsdag 26 november", not "2026-11-26"; a Chip `accessibleName` for "+", `toggles: false`
  for an action). A pill's own row is read by the text it shows; an icon-only button of its own needs `a11ySpeaks`
  + `Accessible.name`; a card with nothing to step to an `accessibleSummary` (weather). Check with `ipc call bar navAudit` (Qt keeps hidden items in the tree: a closed
  card's buttons would be read out). `elements/Accessibility.qml` puts it together; `tests/accessibility_tree.py` shows the result.
  This holds for the bar and the pills that come with it. Someone else's pill is never refused for
  it: most of it comes free from the elements, and the tools (`devtools/check-pill.py`, `navAudit`)
  report, they don't block.
- **Panel or card is the user's choice.** Every card pill works both as a card (grown out of its box,
  beside the tabs) and as a panel (below the bar): its heading, header buttons, keyboard and sizes,
  either way. `peekStyle` / `fullStyle` in a pill's code are only its default; build card features
  that don't depend on the style (`CardHeading`, `CardHeaderRow` adapt to it).
- **A field for a secret** (password, PIN, token) has `echoMode: TextInput.Password`: dots on screen, and
  Qt's "password text" role, so screen readers neither say nor log what's typed, and nothing on the
  accessibility bus gets its text. An accessible name never carries a secret. `tests/secret_fields.py`
  checks it.
- **Every text through `Language.t()`** (`tr()` in Python), by key: `Language.t("<pill>.<key>", { name })`, the
  English in the pill's `languages/en.json`, the translations beside it; the bar's own words as `bar.*`
  in `languages/` (`devtools/language-check.py` finds what's missing). A text with a number is one plural
  entry, its forms chosen by `count`, never one string per number ("in 1 minute"); `tests/plural_test.py` fails on an English "{count} tracks" without its forms
  ([languages/README.md](../languages/README.md)).
  What a screen reader says is in whole words: "minuter", not "min" (read as the word "min").
- **What a pill needs** is in its `<Name>Config.json` `"dependencies"`; the bar's own, the theme
  apps' and the automations' in `dependencies.json`. `commands/check.py` must stay green.
- **Nothing runs that isn't needed**: processes and timers only while a card that shows them is
  open, or while the thing they watch is active (cava while music plays, the window watcher while
  the night light is warm). Polling for a tab only while one of its pills is seen (`elements/Seen.qml`:
  the bar may hide them all for room); a service (an alarm, new mail) always runs. Memory counts: see the pitfalls.
- **The docs move with the code**, each kind in its place ([Diátaxis](https://diataxis.fr)): a
  setting, command, option or requirement into [the reference](reference/) (or a pill's README;
  run `python3 devtools/docs.py` for the generated parts); steps for a task into a [how-to](how-to/);
  how and why it works into [explanation](explanation/); a walk-through for learners into
  [tutorials](tutorials/) (try it as written); rules, pitfalls and testing here. Specs (memory, packages, versions) stay out of the how and why.
- **Each folder has one kind of reader**: `commands/` holds only what a user runs, `devtools/` what
  someone working on ostrobar runs, `tests/` what passes or fails. Nothing imports from those three:
  code that's shared goes into `elements/` (Python and shell in `elements/scripts/`).
  `tests/structure_test.py` checks it.
- A Python script asks an outside service through `elements/scripts/web.py` (it names the app in every
  request, as the services' terms ask), and imports a shared module with `elements/scripts` on its path.
- **Something from elsewhere** (a palette, a font, code, an image) goes into `THIRD-PARTY.md` with
  its licence and copyright, and only if that licence allows redistributing it.
- **Look the same unless the change is the point**: compare screenshots before and after
  ([Testing](#testing)).

## Files

- `config.default.json`: the defaults (boxes, pills, theme, language), every setting explained;
  the user's own `~/.config/ostrobar/config.json` goes over it; `themes/`: the themes; `languages/`: the
  translations, one file per language ([languages/README.md](../languages/README.md))
- `shell.qml` → one `Bar.qml` per monitor (builds the boxes from `config.json` via
  `elements/Config.qml` and `elements/ConfigBox.qml`, coordinates them; `elements/BarNav.qml`: the keyboard
  on it, `elements/GiveWay.qml`: what gives way when there isn't room)
- `elements/`: what the bar and the pills share. The framework: `PillBox.qml`, `ButtonPill.qml`,
  `CardPill.qml`, `PillTheme.qml`, `PythonPill.qml` (a pill from a `pill.py`; its helper module is
  `scripts/ostrobar.py`), and below them `Popover.qml`, `MorphCard.qml`, `BridgeCard.qml`,
  `Bridge.qml` (see [the framework](reference/framework.md#the-building-blocks)); buttons and small parts (`IconButton`, `ActionButton`,
  `Chip`, `Heading`, `MarqueeText`, `WheelArea`, `PauseBars`); `StateFile.qml` (saved state across restarts); `Theme.qml` (colours, icons and sizes from the
  theme), `Language.qml` (text in the chosen language, from `languages/`), `Config.qml` (reads the defaults and the user's `config.json` over them, keeps the last good one,
  and checks them: `Config.problems`, shown by `pills/configCheck`, which `layoutFor` puts first in
  the right row while there are any; `ConfigBox` reports pills it can't make with `reportPill`),
  `RowBoxes.qml` (a row's boxes as a model: only the ones a change touches are made anew), `ConfigText.js` (config.json as text: read with its comments, changed one value at a time), `PillFiles.qml` (what each pill's `<Name>Config.json` says),
  `Location.qml` (the bar's place), `Catalog.qml` (the themes and languages), `Automations.qml` (the theme, do not disturb and the night light by the clock or the sun), `Installs.qml` (your config following what's installed: watches `/var/log/pacman.log` without reading it, asks `commands/install.py --apps --status --tidy`, which takes removed apps out of `themeApps` and keeps `~/.local/state/ostrobar/apps.json`; notifications with actions for new apps and for pills whose packages are gone, and ⚙'s dot)
  and `SpecialWorkspaces.qml` (which special workspace each monitor shows), `Share.qml` (how
  pills use each other: [Share](reference/framework.md#share)), `Services.qml` (pills as
  [background services](reference/framework.md#background-services): config.json `"services"`)
- `pills/<name>/`: one folder per pill, named as in `config.json`: `<Name>Pill.qml`,
  `<Name>Config.json` (dependencies, settings and their defaults), its backend singleton if it has
  one (`Mail.qml`, `Notifs.qml`, `Launcher.qml`, `Music.qml`, `Departures.qml`, `Weather.qml`, `Agenda.qml`,
  …) and its own `scripts/` (mail, SL, weather, calendar via khal, notification focus, launcher
  symbols). `pills/example/` is a template, with a README on making a new pill.
- `theming/`: kitty, Hyprland, GTK, Qt, Firefox (and its forks), Zen, Thunderbird, qutebrowser, Chromium, yazi, mpv, swayimg, Snaps, hyprtoolkit, starship, cava, nvim, hyprlock and the wallpaper in the bar's theme: a template per app and `apply.py`, which
  `Theme.qml` runs when the theme changes ([architecture](explanation/architecture.md#the-apps-in-the-theme))
- `elements/scripts/`: the shared code the bar and the pills run or import: `needs.py` (what's
  needed and missing, reading the config), `language.py` (the one way for Python scripts to say something in the bar's language),
  `configtext.py` (changing config.json in place), `ostrobar.py` (the Python pills' helper), …
- `commands/`: what you run yourself: `install.py` (the install helper; `install.sh` starts it),
  `check.py` (what's missing), `report.py` (a bug report), `restart.sh`
- `devtools/`: for working on ostrobar: `docs.py` (the generated docs), `language-check.py`, `contrast.py`,
  `check-pill.py`, `demo/` (the demo video)
- `tests/`: checks that pass or fail, run before committing, and the screenshot tools ([tests/README.md](../tests/README.md))
- `docs/`: `tutorials/` (learning by doing), `how-to/` (tasks), `reference/` (facts, partly generated by
  `devtools/docs.py`), `explanation/` (concepts, architecture) and this file

## Pitfalls

- **Node isn't the bar's JavaScript**: `tests/*_test.js` run QML functions in node, which has more
  than Qt's engine. `String.matchAll` passed there and threw in the bar (Share's GPX reader); use a
  `RegExp.exec` loop. `tests/qmljs_test.py` lists what the engine lacks: add to it when you find more.
- **`.sort()` needs a consistent comparison**: Qt's `Array.prototype.sort` is C++ `std::sort`, which can
  run for ever when a < b, b < c and c < a can all be true, as with "by structure, else by position
  give or take a few pixels". The keyboard navigation's did, and a Tab in ⚙'s theme editor hung the
  whole bar. Sort such lists with `CardNavigation.sorted` (a merge sort: always ends, stable);
  `tests/qmljs_test.py` refuses a `.sort()` whose comparison has slack (`Math.abs(…) > n ? …`).
- **A Qt module's type hides a bar singleton**: `import QtPositioning` brings its own `Location`, so
  in that file `Location.home` is undefined and `Location.setHome` "not a function"; the map's
  routes "from your place" quietly started in Stockholm. Import such a module qualified
  (`import QtPositioning as Pos`, then `Pos.PositionSource`); `tests/qmljs_test.py` checks this one.
- **An `id` hides a property of the same name**: inside the file, `bars` means the item with `id: bars`,
  not `property int bars`, with no warning. CavaPill once named its Row `bars`, so `Cava.bars = …bars`
  got an object, became 0 and cava had no bars. Give ids names no property of the file has.
- **Wait for the event, not for a while**: when something has to happen after something else (the
  keyboard leaving the bar, a list getting its rows, a card coming back as another view), react to that
  (a property change, `Connections`), or have the one that knows say so (`CardPill.reopening`). A timer
  that guesses how long it takes works on this machine only. Timers are for what's about time itself:
  a debounce (an announcement while ↑ is held), an animation's order, a safety net with a comment.
- **Input methods (fcitx5, IBus) and Hyprland's focus grab don't mix**: while a `HyprlandFocusGrab`
  is on, the input method doesn't compose, a field focused under one never connects to it, and fcitx5
  can stay stuck for every app until it's restarted. So with `Accessibility.inputMethod` (the bar started with
  `QT_IM_MODULE(S)`), `Popover.grabHeld` keeps the grab off; a card closes on the bar losing the
  keyboard instead, and takes the keyboard itself when it opens (`claimKeyboard()`). Hyprland gives the
  keyboard to the window under the pointer when the bar lets go of it (follow_mouse), so a card opened
  by a keybind holds it until the pointer comes onto the card (`CardPill.endReclaim`); a pointer that
  leaves a card for a window still takes the keyboard, and the card closes. Placeholders hide
  while something is being composed (`preeditText`). Tested in the VM (fcitx5 + mozc, pinyin):
  `tests/imfocus_test.sh`, `tests/imtype_test.sh`.
- **Hover reaches only what's inside its parent's bounds**: a mouse area or HoverHandler drawn
  outside its parent (a side bar's fold, a card ahead of its opening animation) never sees the
  pointer, without an error. Size the parents to take it in (`MorphCard`'s bounds follow the open
  card and a fold), or watch the pointer higher up (`PillBox` sees a pill's fold).
  `QT_LOGGING_RULES=qt.quick.hover.trace=true` shows how far down Qt goes.
- **Qt's JavaScript has no `\p{…}` regex classes** (`/\p{Ll}/u` never matches, no error): node runs
  them, so a node test passes and the bar quietly does nothing. Tell letters apart by case
  (`c !== c.toUpperCase()`) instead. `tests/qmljs_test.py` refuses one.
- **No `createImageData` on a Canvas, no `Symbol(…)`.** Qt (seen in 6.12) counts their bytes out when they're
  freed but never in. Its count of memory held ends up below zero, wraps round to an enormous number, and
  from then on every allocation runs a whole garbage collection: the bar stands still until it's
  restarted, long after the call that caused it. For a blank picture, clear the canvas and take
  `ctx.getImageData(0, 0, w, h)`. `tests/qmljs_test.py` refuses both.
- **No `FolderListModel`.** Qt's folder listing runs a thread of its own, and each cost about 5 MB
  of the bar's memory (the settings card had one per scheme, on every monitor: ~80 MB in all). The
  theme and language files are listed by `elements/Catalog.qml` (one short `find`, again on
  `Catalog.refresh()`; the theme files read once, for everyone); list other folders the same way.
- **`shown`, not `visible`.** A hidden box hides its pills, so their `visible` reads false
  even when they want to be shown, and the box would never come back. Boxes decide from `present`
  (`shown`, or still shrinking away: ButtonPill/CardPill animate `reveal`, width and opacity).
- **Binding order.** A signal handler sees the property that changed, but bindings that depend
  on it may not have caught up yet. `PillBox.pillChanged` therefore works from `mode`
  (`styleFor(mode)`), not from `style`; `Theme.icon()` reads `theme.icons`, not the `icons`
  binding.
- **Animation timings in a `Behavior`** follow its `targetValue` (where the value is going), not
  the state that changed it: `duration: root.mode === 0 ? 190 : 0` can still read the old mode
  when the animation starts, and each direction gets the other's timing. See the music pill's
  stage colour.
- **An exclusive keyboard clears a focus grab.** Switching a layer's keyboard focus to `Exclusive`
  while a `HyprlandFocusGrab` is active clears the grab (and its `onCleared` closes the card).
  Take the keyboard exclusively before the grab starts, or pause the grab meanwhile
  (`CardPill.grabPaused`, `claimKeyboard()`, the bar's `navClaiming`).
- **Hover is per item tree.** Qt keeps a parent hovered while the pointer is over its children,
  but not over a sibling drawn on top. That is why tabs live inside the card, and why a whole
  box is one item tree.
- **Quickshell only finds folders that something imports.** A pill folder missing from the
  imports doesn't load its backend properly and doesn't hot-reload. So `pillset/Imports.qml`
  (made by `elements/scripts/pillset.py` at start and every 10 s, not in git) imports every pill
  folder that's there, and `ConfigBox.qml` imports only `qs.pillset`: a folder that's absent (an
  install holds only the pills its config uses) leaves the rest working.
  Folder names can't have dashes (they're QML module names).
- **Equal rows don't rebuild.** A Repeater given a model equal to the old one does nothing, so
  `Config` puts a `revision` in every box's spec (a pill's settings file changed).
- **Changed files restart the bar** (config `"reload"`, default `"restart"`): `elements/Reloads.qml`
  runs `elements/scripts/restart.sh --after 1.5` on Quickshell's `reloadCompleted`, which comes in the
  new bar; with `"watchCommits": true` (a developer's setting, off by default) also when the checkout's
  commit changes (read every 5 s from `.git`): git writes a merge's files as new ones, and Quickshell's
  watcher missed a merge of pill files only (2026-12-03). For work on pills, `"reload": "hot"` (or `OSTROBAR_RELOAD=hot`) reloads in place;
  `tests/hotreload_test.sh` runs the bar that way.
  With `"logRestarts": true` (a developer's setting, off by default) every start and restart goes in
  `~/.local/state/ostrobar/restarts.log` with its reason (`elements/scripts/barlog.sh`); a start after
  a bar that ended with no restart logs it as `ended`. `devtools/restarts.sh` shows it (`--crashes`, `-f`).
- **Quickshell's reload popup never shows** (`shell.qml` inhibits it on every reload, done or failed;
  a failed one is told in a notification of the bar's). The popup is an engine generation of its own,
  and while there are two, `ipc` answers "Not ready to accept queries yet". It goes when its fade-out
  ends, which runs only while its window (top left, under the bar) gets frames: with a card's panel
  open over it, it waited for good, and so did every `ipc` call (2026-12-02, found with gdb: breakpoints
  on `EngineGeneration`'s constructor, `destroy` and destructor; vm-tools/gen.gdb).
- **Renaming a singleton's properties** (`Theme.qml`, a backend) needs a Quickshell restart
  (`commands/restart.sh`: it kills the instance and starts it again through Hyprland, so
  it has Hyprland's environment, `QT_QPA_PLATFORMTHEME` …, as at login; not `qs kill`, which can
  crash Quickshell 0.3.2 into starting the default config): a hot reload can leave parts of
  the bar using the old copy, which shows up as "Unable to assign [undefined]" warnings. Editing a
  theme file or config.json is fine live. The notification history survives a restart, but the
  apps' buttons and reply boxes on older notifications don't.

- **An inline component that doesn't compile** shows only as "<Name> is not a type" where it's
  declared. Some member names do that (a signal `done`; properties `type`, `def`, a function `set`):
  rename them. Declare inline components before the parts that use them.
- **A new QML file used by a changed one** in the same update: a hot reload can come between the two
  writes and fail with "<Name> is not a type" (the new file isn't watched yet, so nothing reloads
  again). `tests/hotreload_test.sh --update` catches it. Load a window that's only sometimes there by
  path (`LazyLoader { source: Quickshell.shellPath("elements/X.qml") }`, as `BarUpdates.qml` does
  `WhatsNew.qml`), or keep it in the changed file.
- **A Process given a new command while it runs** finishes the old run first, then runs the new one:
  the older answer shows for a moment and the newer waits for it (a search typed on, a route
  replanned). Where only the newest counts, ask through `elements/Ask.qml` (a newer one stops the
  older, whose answer is dropped).
- **Names that are taken** in a pill: [the list](reference/framework.md#names-a-pill-cant-use).
- **A FileView's `loaded`** can be false while `text()` already has the file.
- **`sed -i` on a live file** replaces it (a new inode), and Quickshell stops watching it. Write
  files in place; if one stopped reloading, touch another QML file.

## Testing

- `tests/run.sh`: every check that passes or fails, in one command. `quick` (the default, ~10 s, no
  running bar needed) before every commit: `devtools/git-hooks/pre-commit` runs it (install:
  `cp devtools/git-hooks/pre-commit "$(git rev-parse --git-common-dir)/hooks/"`). `vm` (with the bar
  running, on a test machine only: it restarts the bar and moves the pointer) before every merge into a
  bar someone uses, with `--update <old-dir>` holding the tree being updated from
  ([hotreload_test.sh](../tests/README.md#the-tools)).
- `tests/`: screenshots of the bar and every card before and after a change, compared pixel
  by pixel, with real pointer motion for hover, and where every pill is (`ipc call bar pills`).
  How to use it, and what fools a test: [tests/README.md](../tests/README.md).
- `devtools/language-check.py [code …]`: what each language file is missing, has left empty, or no longer
  needs, compared with the text in the code.
- `commands/check.py` (`--all`: every pill, not just the ones on the bar): the dependencies.
- `devtools/contrast.py [theme]`: how readable each theme is: its text colours on the surfaces they're
  drawn on, by WCAG's contrast ratio (AA: 4.5:1 for text, 3:1 for large text and icons).
- `commands/report.py`: a bug report to paste (versions, setup, missing packages, config problems, the
  log's warnings and errors; home folder and mail addresses hidden).
- `commands/install.py --dry-run`: the install helper, asking everything and changing nothing. It
  uses check.py's functions; config.json is changed as text (`find_key` / `set_key`), so the
  comments outside a rewritten value stay; a rewritten `"bar"` loses the comments inside it (a
  copy of the old file goes to `~/.local/state/ostrobar/`). Where a pill goes when it's put back:
  `DEFAULT_BAR` there, the same as `config.default.json`'s `bar`: keep them the same. Piped input works
  (Enter = the default), for testing.
- After switching themes in a test, put back the theme that was on (`ipc call theme get` first).
- New releases of Hyprland, Quickshell or the Hypr apps: `tests/run.sh vm` and `--update` on them,
  then each app the bar reaches by hand (hyprctl's JSON and `eval`, the capture layer rules after
  `hyprctl reload`, hyprlock lock and unlock, hyprpaper on a theme switch, a `nightLight` automation,
  a screenshot). Then `dependencies.json`'s `testedWith` gets the versions (`devtools/docs.py`
  puts them in [requirements.md](reference/requirements.md#tested-with)).

## The demo video

`devtools/demo/record.sh [out.mp4]` records a ~55 s demo of the bar on the monitor at 0,0 (or `$OSTROBAR_MONITOR`) at 60 fps (needs
`gpu-screen-recorder` and `wtype`). It plays on an empty workspace with do-not-disturb on and
restores everything afterwards; hands off the mouse and keyboard while it runs. The pill
positions are at the top of `devtools/demo/demo.py` — update them when the bar's layout changes.
The mail part only browses Sent and cancels its draft; it never sends.
