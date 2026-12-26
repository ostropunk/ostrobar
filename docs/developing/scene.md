# The scene: captures show only what you choose

This page is about recordings and shared screens that show a list of chosen apps, and nothing else. The bar and the plugin
[ostrobar-capture](https://github.com/ostropunk/ostrobar-capture) do it together. It needs a version of the plugin that [isn't published yet](captures.md#how-it-is-hidden).

## What the user gets

The user works as usual, with everything on the screen. Others see a copy of it: the same windows in the same places, but only the chosen ones, with the
wallpaper behind. A window that opens, a notification or a password prompt isn't in the copy until the user has allowed it.

The capture pill and ⚙ turn this on and off, and have the list of apps. The capture pill also shows clearly that it is on.

## Step 1: windows are left out, not only layers

Done in the plugin. Hyprland draws the screen once more for each captured frame, without what has the rule `no_screen_share`. A window also needs the tag
`left-out-of-captures`. Without the tag it is a black box. Its menus follow the window. What fades out is left out too.

## Step 2: a list of what is shown

Done. Two of Hyprland's rules are enough: one hides every window whose class isn't on the list, and one hides every layer but the wallpaper's and
the one that wayscriber draws on. They say what
is *not* to be hidden, with `negative:`, so it doesn't matter which rule comes last. The rules are in the file that Hyprland loads with its config, so they hold from the first moment.

The setting is `onlyChosenApps` with `chosenApps`. The bar and all popups are always hidden then, and an app that is hidden under `apps` isn't shown by the list.

**The list is only offered when the plugin is loaded.** With the rules alone, Hyprland paints black boxes itself. In version 0.57.2 the box for a menu is in the wrong place: the menu of a
hidden layer is seen, and the edge of a hidden window's menu. So are the titles in a group. This was tried on 2026-12-25. The plugin tells the bar when it comes and goes, with Hyprland's event
`ostrobarcapture`. If it goes away, the bar says so in ⚠ at once. The rules stay, so nothing that was hidden is shown: it becomes black boxes.

The plugin's setting `draw_always` leaves out what has no rules, such as the list of an input
method and Hyprland's own messages. Hyprland reports an unknown setting as a mistake when the plugin isn't loaded, so the bar only sends it when it is. It isn't in the file with the rules. When Hyprland reads its config, such a list can be seen until the bar has sent the setting again.

This already works for every program that gets its picture from Hyprland, and with the user's ordinary screen. It doesn't work for programs that [go past Hyprland](captures.md#ways-past-hyprland).

## Step 3: a screen of its own

Done. The same drawing goes to a virtual screen called `ostrobar-shared`, which other programs find as an ordinary screen. The user
sees which screen is shared, and the real one is never chosen by mistake. The setting is `sharedScreen`, with the name of the real screen to show.

**The bar creates the screen, and the plugin draws on it.** The bar has Hyprland make it with `hyprctl output create headless`. It gets the same size and refresh rate as the real one. The plugin's settings
`shared_screen` and `shared_screen_shows` name the two screens. Programs that share the virtual screen get a new picture each time the real one changes. The virtual one is only drawn when
a program waits for a picture of it.

**If something fails, nothing of the real screen is seen.** If the plugin can't draw, the picture is black. If the plugin or the real screen goes away, the bar removes the virtual one, and the
sharing ends. Without the plugin it would be an ordinary screen, and if it were the only one, Hyprland would move all windows there. For the moment until the bar has removed it, a window on it can be seen without the plugin, unless
it is hidden.

- Hyprland's own mirroring can't be used. A mirrored screen shows the finished picture, so without the plugin it would show everything. Programs can't
  choose it either, because Hyprland doesn't tell them about it.
- The screen is far to the left of the others. To the right, it would push away screens that Hyprland places by itself. A real screen with the position `auto-left` ends up beside it, too far away for the pointer.
- It has a workspace with the same name, so that it doesn't take one of the user's numbers. The rules for both are in the file that Hyprland loads with its config. Otherwise the size would
  change for a moment, in the middle of a meeting, each time the config is read.
- No pill hears about the screen or its workspace, because `crates/compositor` leaves them out. The bar and the prompter don't open there.
- The mouse can't move the pointer there, but a shortcut for the next screen does. The bar then takes the user back to the real screen.
- The screen stays when the bar stops, so that a restart doesn't end a meeting. The next bar removes it if it shouldn't be there.

## What is known not to work

- A group with a hidden window has no title bar in the copy, because it has the titles of all the windows.
- A hidden window in full screen covers the others on the real screen. They aren't drawn then, so the copy shows only the wallpaper.
- The gap where a hidden window is can be seen.
- When the screen is locked, the copy is black.

## How others do it

[wl-mirror](https://github.com/Ferdi265/wl-mirror) (GPL-3.0-or-later) shows a whole screen or a part of it in a window, but can't leave anything out. No code is taken from it.
