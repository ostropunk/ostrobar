# The scene: captures show only what you choose

This page is about recordings and shared screens that show a list of chosen apps, and nothing else. The bar and the plugin
[ostrobar-capture](https://github.com/ostropunk/ostrobar-capture) do it together. The third step is only a plan.

## What the user gets

The user works as usual, with everything on the screen. Others see a copy of it: the same windows in the same places, but only the chosen ones, with the
wallpaper behind. A window that opens, a notification or a password prompt isn't in the copy until the user has allowed it.

The capture pill turns this on and off, has the list of apps, and shows clearly that it is on.

## Step 1: windows are left out, not only layers

Done in the plugin. Hyprland draws the screen once more for each captured frame, without what has the rule `no_screen_share`. A window also needs the tag
`left-out-of-captures`. Without the tag it is a black box. Its menus follow the window. What fades out is left out too.

## Step 2: a list of what is shown

Done. Two of Hyprland's rules are enough: one hides every window whose class isn't on the list, and one hides every layer but the wallpaper's. They say what
is *not* to be hidden, with `negative:`, so it doesn't matter which rule comes last. The rules are in the file that Hyprland loads with its config, so they hold from the first moment.

The setting is `onlyChosenApps` with `chosenApps`. The bar and all popups are always hidden then, and an app that is hidden under `apps` isn't shown by the list.

**The list is only offered when the plugin is loaded.** With the rules alone, Hyprland paints black boxes itself. In version 0.57.2 the box for a menu is in the wrong place: the menu of a
hidden layer is seen, and the edge of a hidden window's menu. So are the titles in a group. This was tried on 2026-12-25. The plugin tells the bar when it comes and goes, with Hyprland's event
`ostrobarcapture`. If it goes away, the bar says so in ⚠ at once. The rules stay, so nothing that was hidden is shown: it becomes black boxes.

The plugin's setting `draw_always` leaves out what has no rules, such as the list of an input
method and Hyprland's own messages. Hyprland reports an unknown setting as a mistake when the plugin isn't loaded, so the bar only sends it when it is. It isn't in the file with the rules. When Hyprland reads its config, such a list can therefore be seen until the bar has sent the setting again.

This already works for every program that gets its picture from Hyprland, and with the user's ordinary screen. It doesn't work for programs that [go past Hyprland](captures.md#ways-past-hyprland).

## Step 3: a screen of its own

Not begun. The same drawing goes to a virtual screen (`hyprctl output create headless`), which other programs find as an ordinary screen with a name of its own. Two things get better: the user
sees which screen is shared, and the real one is never chosen by mistake. If something fails, that screen is empty.

What Hyprland's source (0.57.2) says about it:

- Hyprland's own mirroring can't be used. A mirrored screen shows the finished picture, so without the plugin it would show everything. Programs can't
  choose it either, because Hyprland doesn't tell them about it.
- An ordinary virtual screen gets a workspace, and windows and the pointer can go there. It should be placed far from the others, with a workspace of its own, and the bar must leave it alone.
- When the real screen has been drawn, the virtual one has to be drawn too. The programs are only told about the first, so they don't draw twice as much.

## What is known not to work

- A group with a hidden window has no title bar in the copy, because it has the titles of all the windows.
- A hidden window in full screen covers the others on the real screen. They aren't drawn then, so the copy shows only the wallpaper.
- The gap where a hidden window is can be seen.
- When the screen is locked, the copy is black.

## How others do it

[wl-mirror](https://github.com/Ferdi265/wl-mirror) (GPL-3.0-or-later) shows a whole screen or a part of it in a window, but can't leave anything out. No code is taken from it.
