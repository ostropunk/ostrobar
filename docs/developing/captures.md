# What others may see

This page is about leaving the bar, popups and apps out of screenshots, recordings and shared screens. It is for those who change the
bar or the plugin [ostrobar-capture](https://github.com/ostropunk/ostrobar-capture). What the user can do is [described here](../reference/setup.md#what-others-may-see).

## What the user gets

In ⚙ → **Captures** there is one list of pills and one of apps. Each is *shown* or *left out*. An app can also get a *black box*, so that others see
that something is there. The choice holds for all captures. A pill or an app can suggest that it is private, but the user decides.

On the user's own screen, a hidden pill gets a box of its own with a border in the accent colour. Everything else stays the same, also for a screen reader.

## How it is hidden

The bar with all its pills and cards is a single layer, as large as the screen. Hyprland can hide a whole layer from captures, but not a part of
one. Its rule `no_screen_share` paints the whole layer black, and that is the whole screen. The plugin leaves the layer out instead. **If one pill is left out, the whole layer has to be.** With the plugin, captures show [a copy of the rest](#a-copy-of-the-bar).

An app is hidden with Hyprland's window rule `no_screen_share`, which gives a black box. For an app that should be left out, the bar also sets the tag `left-out-of-captures`:

```lua
hl.window_rule({ match = { class = "^example$" }, no_screen_share = true, no_anim = true, tag = "+left-out-of-captures" })
```

Hyprland shows a hidden layer or window while it fades out. So whatever is hidden gets the rule `no_anim` too, and disappears at once.

The rules are sent to Hyprland at once when something changes. Hyprland forgets them each time it reads its config, so the bar also writes them to a file, `~/.local/state/ostrobar/captures/hyprland.lua`. The file
with the bar's shortcuts loads it, so the user's `hyprland.lua` needs only one line for both.

**The published version of the plugin only leaves out layers.** These need a newer version, which isn't published yet:

- the tag, so that an app is left out and not only black
- [the copy of the bar](#a-copy-of-the-bar)
- [the list of chosen apps, and the screen to share](scene.md)

The bar asks Hyprland for the plugin's setting `draw_always`, which only the newer version has. With the published version, the bar does the same as without a plugin.

Showing only what the user has chosen is described in [the scene](scene.md).

## A copy of the bar

While a pill is left out, each bar has a copy of itself without that pill, in a layer called `ostrobar-copy`. Captures show the copy, and never the bar's own layer. The
code is in `crates/bar/src/bar_copy.rs`.

- **The copy lies right under the bar.** The bar covers it, so the user never sees it. A see-through bar becomes a little more solid where the copy is, but not where the hidden pill is. When a card closes, the
  copy can be one picture behind.
- **It is only a picture.** The bar draws itself twice from the same measurements: once with everything, and once without what is left out. The cursor, the keyboard and a screen
  reader never meet the copy.
- **There is a gap where the pill is.** A box with a hidden pill is divided there, on the user's own screen too. The hidden part has a border in the accent colour, and its shape tells the same to those
  who can't see the colour. Since both the bar and the copy have the same boxes, nothing moves between them. The gap tells that something is hidden, and how wide it is, but not what.
- **Cards follow their pill.** The card of a hidden pill isn't in the copy, and the card of a shown one is. A drop-down list is a window that belongs to the bar's own layer, so captures don't show it.
- **A pill that lists everybody's notifications is left out too**, because the list has those of the hidden pill. The bar recognises it by `"takes": ["org.freedesktop.Notifications"]` in its
  `<Name>Config.json`. It is shown if the user has chosen to show the popups.
- **When another pill is hidden, a new copy is made.** The old picture would show the pill until it was drawn again.
- **The ⚠ box is never in the copy**, because it can have a message from a hidden pill.
- **The copy is there all the time**, and not only while a capture runs. Then nothing depends on when a capture starts, and screenshots are right too. It costs one more picture as large as the screen. For 1920×1080 that is about 8 MB, and the graphics card keeps two or three of them.

There is no copy, and nothing of the bar is shown, when:

- the plugin isn't loaded. Hyprland would paint the bar's own layer black, over the copy
- the bar is hidden for another reason: the user has chosen it, an app is hidden, only chosen apps are shown, or something in the setting can't be understood
- the setting hides a pill that doesn't exist. The name is probably misspelled, and nobody knows which pill the user meant

Hyprland draws the copy first because of its rule `order`. Another bar on the same screen can push a bar aside. The bar asks Hyprland where its layers are, and draws nothing in the copy until it knows. It asks again each time a layer opens or closes.

**Popups** already have a window for each group. Today, all of them are hidden together. A group for each hidden app would let the others be shown, but that isn't made. What isn't known to belong to a shown app is private.

## Ways past Hyprland

Some programs read the picture straight from the graphics card, and Hyprland can't leave anything out there. `gpu-screen-recorder` does so for a screen (`-w <screen>`) and an
area (`-w region`). So do some programs for remote desktops. A projector that mirrors the screen also shows everything.

- When something is left out, the capture pill always records through the screen picker, which goes through Hyprland. The recorder can't take an area that way, so
  the card doesn't offer to record one, and says why. Screenshots of an area still work.
- A recording that reads the screen directly may already be running when the user hides something. The card then says that the recording shows it.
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
- **Automatic popups are left out as soon as any pill or app is.** Mail and most other pills send ordinary notifications. The notification pill shows them all. Which popup
  belongs to a hidden pill isn't always known: the sender's name can be missing, wrong or late.
- **A choice to show them holds only for what was hidden then.** When something new is hidden in ⚙, `shown` becomes `automatic` again. The page says so. While a pill is hidden
  and there is no copy, the bar's switch can't be used, because the choice would have no effect until later. What is written by hand in the file stays.
- **An automatic bar is left out as soon as any app is.** Its pills show the titles and pictures of windows.
- A word that isn't one of the choices leaves the thing out, and ⚠ tells about it. The user has tried to hide something. The setting itself can also be wrong, such as `"pills": "leftOut"` or a misspelled name. The bar and all popups are then left out until it is corrected.
- Under `apps`, the name is the class of the app's windows. `passwordPrompts` stands for all windows that ask for a password.
- The names of windows are only taken from a program's own source or desktop file, and the source is written beside each in `crates/core/src/captures.rs`. The page in ⚙ says which
  of them it recognises among the windows open now. A program that has several names, such as one for X11, is hidden under all of them.
- A pill suggests that it is private with `"private": true` in its `<Name>Config.json`. For apps, the bar has a short list, with password managers and windows that ask
  for a password. **A suggestion changes nothing by itself.** Without the plugin, a single private pill turns the whole screen black in every screenshot. Nobody should get that without having chosen it. ⚙ marks what is suggested in words, and one button follows all suggestions.
- Before a recording starts, the capture card says in words what is left out.
