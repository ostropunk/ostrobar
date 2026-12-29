# Changelog

What changed from one version to the next. The newest is first.

## Unreleased

- **Clearer texts**: the texts in the bar and in the set-up are rewritten in all 14 languages. They are shorter, and errors say what to do.
- **Accessibility switches**: large text, high contrast and less motion turn on and off right away under ⚙ → Accessibility.
- **A prompter**: `ostrobar prompter speech.txt` shows a text that scrolls near the camera while you present or record. It is hidden in recordings and screen sharing.
- **Show only chosen apps**: under ⚙ → Captures, and in the capture card, you can choose the only apps that others see. Everything else is hidden, also what you open later. It needs the capture plugin.
- **An extra screen to share**: under ⚙ → Captures you can get a screen that shows yours without what you hide. Share that one in a meeting, and you never share your own by mistake. It needs the newest capture plugin.
- **Drawing on the screen**: a new guide shows how to do it with the program wayscriber. Its toolbar is hidden from others when the capture plugin runs, and what you draw is always shown.
- **A magnifying glass**: a round one can follow the cursor and enlarge what is under it. It is a plugin for Hyprland that you install under ⚙ → Accessibility.
- **Fewer programs to install**: screenshots no longer need `hyprshot`, and the brightness no longer needs `brightnessctl`.
- **Providers of your own**: the weather and the departures can come from a program that you write, if your service isn't among ours.
- **Screen readers**: they now say what changes in an open card, such as search results, errors and "Saved". Names are shorter, with the rest after them, and clocks and timers aren't read again every second. A pill's button says whether its card is open, and items in a list say which one they are and how many there are.
- **No more crashes when a pill changes**: the bar no longer stops when a text field goes away while you type in it, or when ⚙ is taken off the bar while you try a theme's colours.
- **If the bar crashes**: it starts again by itself, so that you don't miss alarms and notifications. If it crashes five times in a row it stays closed, and `ostrobar log` says why.
- **Modes and automations**: a mode that an automation has turned on can now be turned off by hand. If you change an automation while it is active, the change is used at once.
- **Keyboard shortcuts**: the page in ⚙ is shown also when Hyprland has two shortcuts with the same key, such as one for when it is pressed and one for when it is released.
- **The keyboard**: it is given back at once when you leave a notification that you were answering, and when a pill with an open field is taken off the bar.
- **Cards and popups**: a small card always closes after the cursor has left it, and a popup that waited for a card is shown when that card goes away.
- **Mail**: files that you choose for a new mail always end up in that mail, and a draft that couldn't be saved is kept. A corrected password is tried, instead of being called refused.
- **Alarms and timers**: an alarm for an event keeps its day when you turn it off and on, and a timer that you have paused or deleted no longer rings.
- **Events**: the event that you are writing is kept when an earlier one has been saved, and you are told if an event couldn't be saved.
- **Text messages**: a message to a new number is sent only once, and what you had begun to write is kept when you open another conversation.
- **Notifications**: as many are shown as there is room for, and those that wait are held back when a mode asks for it.
- **Recordings and streams**: a stream that you turn off while the keyring asks for its password never goes live. Recordings and streams can be stopped while they start, and pressing stop twice no longer spoils the recording. If the bar restarts just as one starts, it is stopped and doesn't go on without you knowing.
- **Switches**: a button that is a switch shows the right state after a command that fails or takes long. A switch, a choice, a time or a colour in a card goes back if it couldn't be changed.
- **Taking things back**: an alarm that you take away in the departures is also removed if the clock was just starting again.
- **More trips to choose from**: the trip planner in the departures now usually shows six trips or more, and you can press **Later trips** or **Earlier trips** to see others. Before, you often got only one or two from SL. A trip on another day says which day.
- **The weather's source**: the card links to the service that the forecast comes from.
- **Pictures of windows**: a right click on a workspace shows them even if you have turned off the preview on hover.
- **Lights and keyboards**: a screen, a keyboard light or a keyboard that you connect later is found.
- **Map**: it stays where you put it while your computer is being found, and holes in it are filled when the network is back.
- **Updates**: the list is right after an update that ended while the pill was checking.
- **Settings**: a change that couldn't be saved is no longer shown as if it were, and a theme with a name is saved only once.
- **Other apps' themes**: they get the theme even if one of their files is your own.
- **Slow starts**: the battery, the network, Bluetooth, players and icons in the tray are shown even if they couldn't answer at first.
- **Calculations**: one that takes too long is stopped after five seconds, so that the next one works.
- **Mails with links**: the bar no longer crashes when you close one while a screen reader is running.
- **Calendar**: the card shows when an event is saved, and that an event needs a title.
- **Phone**: a notification says when your files are being sent to the phone, or that it didn't work.
- **Copying**: a screenshot or a text that you have copied can still be pasted after the bar has been restarted.
- **Music**: a middle click just as the small card opens pauses the music once, not twice.
- **Weather**: in the set-up, the names of the fields are no longer cut off. If the place can't be saved, the keyboard stays on Save.
- **Sending to other pills**: you are told if the receiver didn't accept what you sent.
- **Map**: it says that it is searching, and what to do if the service doesn't answer.
- **Mail**: a mail you are writing is saved in Drafts when you close the card, and the card asks what to do with it when you open it again. You can also continue on it from Drafts. Esc asks if you want to save it. Ctrl+Enter sends from every field, and you are asked if the subject is missing.
- **Deleting mail**: in the trash, the button now says that the mail is deleted for good.
- **Unsent messages**: a mail or a text message that can't be sent comes back, even if you have started on another one.
- **Buttons**: the check that stops dangerous commands, such as one that erases your home folder, now also sees them behind `timeout`, `env` and similar programs.
- **Recording**: you are told if a recording, a replay or a stream can't start because the screen isn't known.
- **Departures**: the pill no longer works without rest after a place is sent to it before you have chosen a stop.
- **Calendar**: without a network, the place of an open event is searched for again after a minute or when you open the event again, and not all the time.
- **Mail without a network**: if the mail server can't be reached when the computer starts, the pill now tries again by itself. If the server refuses the password, the pill tries more and more seldom, and then waits for you, so that your account isn't locked. A notification tells you once. If the server is only busy, the pill goes on trying. The tab shows when new mail doesn't come in.
- **Replies from a notification**: if your answer would go to any other address than the sender's, it waits in the mail card instead of being sent.
- **Archiving mail**: works on mail servers without a trash too. Problems with folders are explained in your language.
- **Deleting for good**: you are asked before a mail in the trash is deleted for good.
- **Replies in notifications**: a reply to a mail that couldn't be sent is no longer lost. You find it in the mail card, addressed and linked to the mail that you answered.
- **Weather**: the card tells the truth if your place was saved but not your contact details.
- **When to leave**: the calendar names the place that the trip starts from, and only says "home" if it is your home.
- **Night light**: a pause only lasts for the night when you made it, so the next evening `ostrobar nightLight` no longer says that it is paused.
- **Popups**: a notification goes away in time even if you open and close cards meanwhile, and the cards close more smoothly.
- **Several tabs in a pill**: if there is no room for one of them, the others are still updated.
- **What you have typed stays**: a text with several lines, such as a mail you are writing, no longer goes back to an earlier text in the card when the theme changes or the card gets another size.
- **Rounded corners**: `look.radius` is at most half of your own `pillHeight`, and not of the theme's.
- **Settings with names**: the countdown before a recording, and the workspace and start command of Signal, now have names and explanations under ⚙ → Pills.
- **Capture**: errors name a setting as ⚙ does, and say so when replays could not be turned on.
- **Alarms**: a changed name, text or length also reaches the systemd timer that rings when the bar is not running.
- **Misspelled names** inside the settings of Departures and Notifications are shown under ⚠.
- **The set-up** installs SDDM, a text editor and the build tools with the package manager of your system, not only with pacman.
- **While you are away**: the time, a countdown, the length of a recording and the minutes to the next departure stay right on the screen. Only fetching from the network stops, and the checks of your own buttons. The weather says when it was fetched if it has become old.
- **While the screens are off**: the pills rest, so the audio bars no longer run on a dark screen. When a screen comes on, everything is right at once.
- **For your own pills**: `visible` now also says whether the user is away, as `userAway`. `visible` alone means that the pill is shown, on a screen that is on.
- **What others may see**: hide single pills and apps in screenshots, recordings and screen sharing, under ⚙ → Captures. An app can also be shown as a black box. ⚙ suggests what can show private things. If you hide a pill, others see the rest of the bar, if you have the capture plugin. On your own screen, the hidden pill then has a coloured border. If you hide an app, the whole bar is hidden. All notification popups are hidden in both cases.
- **Recording an area** no longer shows what you have hidden. While something is hidden, you can only record a whole screen, and the card says why.
- **Apertiph**: the picture viewer Snaps is now called Apertiph, and follows the theme under its new name. If you hid Snaps in captures, hide Apertiph too.
- **New names**: many settings, commands and shortcuts have names that say more clearly what they are. The old names no longer work. The bar
  tells you which names it doesn't know, so replace them in your settings. If you have made a pill
  of your own, compare it with [the protocol](docs/reference/protocol.md) too, since many messages have new names.

| Where | Old name | New name |
|---|---|---|
| `config.json` | `reload` | `afterUpdate` |
| `config.json` | `awayAfter` | `awayAfterMinutes` |
| `config.json` | `roundHomeTo` | `roundHomeToMetres` |
| `config.json` | `loginScreen` | `loginScreenTexts` |
| `config.json` | `captures`: `"noBar": true` | `"bar": "leftOut"` |
| `config.json` | `captures`: `"noNotifications": true` | `"popups": "leftOut"` |
| `config.json` | `themeApps.snaps` | `themeApps.apertiph` |
| `config.json` | `lens.border` | `lens.borderWidth` |
| Any pill | `optional` | `hideFirst` |
| Any pill | `yields` | `hiddenByCards` |
| A box | `grow` | `cardsOpenTowards` |
| `giveWay` | `hide weather` | `move weather` |
| A mode | `overlay` | `aboveFullscreen` |
| A mode | `open` | `startCommand` |
| A mode | `streams` | `popupGroups` |
| An automation | `dnd` | `doNotDisturb` |
| `extras` | `notification.dnd` | `notification.doNotDisturb` |
| `extras` | `mail.notices` | `mail.ownNotifications` |
| `extras` | `signal.notices` | `signal.ownNotifications` |
| Audio bars | `optional` | `hideFirst` |
| Bluetooth | `low` | `lowBattery` |
| Brightness | `osd` | `showChanges` |
| Buttons | `checkEvery` | `updateEverySeconds` |
| Calendar | `refreshAfter` | `updateEveryMinutes` |
| Calendar | `alarmBefore` | `alarmMinutesBefore` |
| Clock | `ringFor` | `ringSeconds` |
| Clock | `snooze` | `snoozeMinutes` |
| Clock | `ringLate` | `maxLateMinutes` |
| Departures | `walk` | `walkMinutes` |
| Departures | `boardLow` | `updateWhenMinutesLeft` |
| Departures | `boardOld` | `updateWhenMinutesOld` |
| Departures | `openAfter` | `maxAgeSecondsOnOpen` |
| Departures | `lineAfter` | `maxAgeSecondsOnLine` |
| Departures | `colors.ship` | `colors.boat` |
| Departures | `stop.tripId` | `stop.plannerId` |
| Launcher | `search` | `searchAddress` |
| Mail | `unsaved` | `whenLeftUnfinished` |
| Mail | `"discard"` | `"dontSave"` |
| Map | `tiles` | `tileServer` |
| Map | `layers` | `layerChoices` |
| Map | `locate: "home"` | `locate: "bar"` |
| Music | `step` | `seekSeconds` |
| Notifications | `streams` | `popupGroups` |
| Notifications | `overlay` | `aboveFullscreen` |
| Power | `lock` | `lockCommand` |
| Screen capture | `countIn` | `countdownSeconds` |
| Sound | `osd` | `showChanges` |
| Sound | `most` | `maxVolume` |
| System | `interval` | `updateEverySeconds` |
| Updates | `checkEvery` | `updateEveryHours` |
| Weather | `refresh` | `updateEveryMinutes` |
| Window title | `most` | `maxCharacters` |
| Workspaces | `preview` | `windowList` |
| Workspaces | `thumbnails` | `pictures` |
| Shortcuts in `keys.json` | `bar.nav` | `bar.toggleKeyboard` |
| Shortcuts in `keys.json` | `bar.lensIn` | `bar.lensZoomIn` |
| Shortcuts in `keys.json` | `bar.lensOut` | `bar.lensZoomOut` |
| Shortcuts in `keys.json` | `capture.save` | `capture.saveReplay` |
| Commands | `bar nav` | `bar toggleKeyboard` |
| Commands | `bar navTo` | `bar focusPill` |
| Commands | `automations pause` | `nightLight toggle` |
| Commands | `automations setPause` | `nightLight setPause` |
| Commands | `automations pauseState` | `nightLight pauseState` |
| Commands | `lens state` | `lens get` |
| Commands | `lens in, lens out` | `lens zoomIn, lens zoomOut` |
| Commands | `location home` | `location getHome` |
| Commands | `location atHome` | `location setAtHome` |
| Commands | `share catalog` | `share receivers` |
| Commands | `setup --access` | `setup --accessibility` |
| Commands | `settings … access` | `settings … accessibility` |
| Commands | `atlas place` | `atlas chosenPlace` |
| Commands | `launcher mode` | `launcher tab` |
| Commands | `capture shot` | `capture screenshot` |
| Commands | `capture stop` | `capture stopRecording` |
| Commands | `capture save` | `capture saveReplay` |
| Commands | `notification dnd` | `notification doNotDisturb` |
| Commands | `notification setDnd` | `notification setDoNotDisturb` |
| Commands | `notification dndState` | `notification doNotDisturbState` |
| Commands | `notification open` | `notification openNewest` |
| Commands | `notification reply` | `notification replyToNewest` |
| Commands | `music peek` | `music togglePeek` |
| A pill of your own: its config | `several` | `idSetting` |
| A pill of your own: its config | `service` | `serviceText` |
| A pill of your own: its config | `keeps` | `storedData` |
| A pill of your own: its config | `menu (for Hyprland)` | `opensAppMenu` |
| A pill of your own: Python | `bar()` | `meter()` |
| A pill of your own: Python | `listing(show=)` | `listing(rows=)` |
| A theme of your own | `made` | `recipe` |
| A theme of your own | `made.set` | `recipe.matchingColors` |
| A theme of your own | `made.pins` | `recipe.fixedColors` |

## 0.2.0

The first release of ostrobar, a status bar for [Hyprland](https://hypr.land) where every part, called a pill, is a program of its own.

- **29 pills**: clock, calendar, weather, departures, map, mail, music, notifications, screenshots, an app launcher and more. Choose the ones you want and where they sit.
- **Looks**: several themes, which your terminal, browser and other apps can follow.
- **Your way**: change everything under ⚙, or in one text file. Use the mouse, the keyboard alone or a screen reader.
- **Your own commands**: the Buttons pill has buttons that run your commands, and switches that turn things on and off. Add as many as you like.
- **Mistakes in the text file**: the bar points out what's wrong, such as a misspelled pill setting. It can correct many of them, but only when you press the button for it.
- **By itself**: automations, such as a dark theme after sunset, and modes, such as a smaller bar while you play a game. A mode can also run a command when it turns on, and another when it turns off.
- **14 languages**: English and Swedish are checked by people who speak them. Help with the others is welcome.
- **Installing**: one command downloads the bar and asks how you want it. It needs Hyprland 0.55 and GTK 4.18, or newer: see [Install ostrobar](https://github.com/ostropunk/ostrobar/blob/main/docs/how-to/install.md).
