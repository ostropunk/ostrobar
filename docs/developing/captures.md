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

Showing only what the user has chosen is described in [the scene](scene.md).

Showing the rest of the bar when one pill is left out needs a second layer. That is only a [plan](#plan-a-shown-and-a-private-bar).

## Plan: a shown and a private bar

This isn't built. Today the whole bar is hidden when one pill is. It needs the plugin, because without it Hyprland paints the private layer black, and that covers the whole screen.

While a capture runs, the bar becomes two layers of the same size, on top of each other. One is **shown** and one is **private**. Each pill has its place in both, but is
drawn in only one. In the other its place is empty and see-through. A box with both kinds of pills becomes separate boxes. When the capture ends, there is one layer again. If nothing is
private, there is never more than one.

**One bar, drawn on two layers.** The private layer is the bar of today, with all its buttons and cards. The shown layer has none: it only gets a picture of the
shown pills. The bar makes both pictures when it draws itself, from the same measurements. This answers most questions at once:

- *The same places.* There is one layout. When the clock gets wider, both pictures are drawn with the new widths. They are two surfaces for Hyprland, though, so
  it may show the new picture of one a frame before the other.
- *The pointer, the keyboard, the Tab key and the screen reader* only meet the private layer, which works as today. The shown one lets the pointer through.
- *A pinned card* takes clicks on the whole screen, as today.
- *The lists that a card opens* belong to the private layer, so captures don't show them. A shown card's list is therefore missing in the capture.

**The names never change.** `ostrobar` is always private while something is hidden, and `ostrobar-shown` never is. No rule is changed when a capture starts or ends, so a rule that comes too late can't show anything.

**The start.** A capture may begin before the bar knows. The bar is then one layer, and all of it is private. Hyprland tells the bar that a capture runs, and the bar draws the shown
pills on their own layer. If that is late, the bar is missing from the first frames, but nothing private is seen. Only when the shown layer is on the screen does the private one
stop drawing the same pills. For a frame or two, both draw them. The end goes the other way.

**Screenshots** by other programs are over before the bar can split. The whole bar is then left out. The capture pill can split the bar first and then take the picture.

**A pill that changes while a capture runs**, from shown to private, is taken away from the shown layer first. The private layer draws it when that frame is on the screen. The user may see a short gap.

**What is behind.** The shown layer lies under the private one. It draws the bar's background, if there is one, and the private layer doesn't. So it is
never drawn twice. A private card covers shown pills, as today. In the capture the shown pills are whole. A shown card that opens over private pills lies under them, so the private layer has to
leave that area empty.

**What others can still see.** The gap tells that something is hidden, and how wide it is. It doesn't tell what. The gap moves the other pills when the hidden one
gets wider, such as when mail comes. Only a fixed place for hidden pills would change that.

**Side bars and bars at the bottom** are drawn by the same code and need nothing of their own.

**The cost** is one more transparent picture as large as the screen while a capture runs (about 8 MB for 1920×1080, times the two or three that the graphics card keeps), and one more layer for Hyprland to draw.

**Popups** already have a window for each group. One more group for each hidden app would let the others be shown. What isn't known to belong to a shown app is private.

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
