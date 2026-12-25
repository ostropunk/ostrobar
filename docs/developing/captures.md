# What others may see

This page is about leaving the bar, popups and apps out of screenshots, recordings and shared screens. It is for those who change the
bar or the plugin [ostrobar-capture](https://github.com/ostropunk/ostrobar-capture). What the user can do is [described here](../reference/setup.md#what-others-may-see).

## What the user gets

In ⚙ → **Captures** there is one list of pills and one of apps. Each is *shown* or *left out*. An app can also get a *black box*, so that others see
that something is there. The choice holds for all captures. A pill or an app can suggest that it is private, but the user decides.

Nothing changes on the user's own screen, or for a screen reader.

## How it is hidden

The bar with all its pills and cards is a single layer, as large as the screen. Hyprland can hide a whole layer from captures, but not a part of
one. **If one pill is left out, the whole bar therefore is.** Its rule `no_screen_share` paints the whole layer black, and that is the whole screen. The plugin leaves the layer out instead.

An app is hidden with Hyprland's window rule `no_screen_share`, which gives a black box. For an app that should be left out, the bar also sets the tag `left-out-of-captures`:

```lua
hl.window_rule({ match = { class = "^example$" }, no_screen_share = true, no_anim = true, tag = "+left-out-of-captures" })
```

Hyprland shows a hidden layer or window while it fades out. Whatever is hidden therefore gets the rule `no_anim` too, and disappears at once.

The rules are sent to Hyprland at once when something changes. Hyprland forgets them each time it reads its config, so the bar also writes them to a file, `~/.local/state/ostrobar/captures/hyprland.lua`. The file
with the bar's shortcuts loads it, so the user's `hyprland.lua` needs only one line for both.

The released plugin doesn't know the tag yet, so such an app is a black box too.

Showing the rest of the bar when one pill is left out was tried on paper, and stopped: the bar would have to tell the plugin about each part of its layer, for each movement.
Showing others only what the user has chosen is simpler and safer, and is to be tried next.

## Ways past Hyprland

Some programs read the picture straight from the graphics card, and Hyprland can't leave anything out there. `gpu-screen-recorder` does so for a screen (`-w <screen>`) and an
area (`-w region`). So do some programs for remote desktops. A projector that mirrors the screen also shows everything.

- When something is left out, the capture pill always records through the screen picker, which goes through Hyprland. The recorder can't take an area that way, so
  the card doesn't offer to record one, and says why. Screenshots of an area still work.
- If a recording that reads the screen directly is already running when the user chooses to leave something out, the card says that the recording shows it.
- The page in ⚙ says that other programs may go past Hyprland.

## The setting

One place in `config.json`, for all captures:

```json
"captures": {
    "bar": "automatic",
    "popups": "leftOut",
    "pills": { "mail": "leftOut" },
    "apps": { "org.keepassxc.KeePassXC": "blackBox" }
}
```

- `bar` holds for each pill that isn't under `pills`, and `popups` for all popups. They are `automatic`, `shown` or `leftOut`.
- **Automatic popups are left out as soon as any pill or app is.** Mail and most other pills send ordinary notifications, and the notification pill shows them all. Which popup
  belongs to a hidden pill isn't always known: the sender's name can be missing, wrong or late.
- **A choice to show them holds only for what was hidden then.** When something new is hidden in ⚙, `shown` becomes `automatic` again, and the page says so. While a pill is hidden,
  the bar's switch can't be used, because the choice would have no effect until later. What is written by hand in the file stays.
- **An automatic bar is left out as soon as any app is.** Its pills show the titles and pictures of windows.
- `noBar` and `noPopups` become `"bar": "leftOut"` and `"popups": "leftOut"`.
- A word that isn't one of the choices leaves the thing out, and ⚠ tells about it. The user has tried to hide something. If the setting itself is written in the wrong way, such as `"pills": "leftOut"` or an old or
  misspelled name, the bar and all popups are left out until it is corrected.
- Under `apps`, the name is the class of the app's windows. `passwordPrompts` stands for all windows that ask for a password.
- The names of windows are only taken from a program's own source or desktop file, and the source is written beside each in `crates/core/src/captures.rs`. The page in ⚙ says which
  of them it recognises among the windows open now. A program that has several names, such as one for X11, is hidden under all of them.
- A pill suggests that it is private with `"private": true` in its `<Name>Config.json`. For apps, the bar has a short list, with password managers and windows that ask
  for a password. **A suggestion changes nothing by itself.** Without the plugin, a single private pill turns the whole screen black in every screenshot, and nobody
  should get that without having chosen it. ⚙ marks what is suggested in words, and one button follows all suggestions.
- Before a recording starts, the capture card says in words what is left out.
