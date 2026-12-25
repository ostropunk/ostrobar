# What others may see

This page is the design for leaving single pills and apps out of screenshots, recordings and shared screens. It is for those who change the
bar or the plugin [ostrobar-capture](https://github.com/ostropunk/ostrobar-capture). What the user can do is [described here](../reference/setup.md#what-others-may-see).

**Built:** the setting, the page in ⚙, the capture card, and hidden apps. **Not built yet:** showing the rest of the bar when one pill is left out. Until then, the whole
bar is left out, so that nothing private is shown.

## What the user gets

In ⚙ → **Captures** there is one list of pills and one of apps. Each is *shown* or *left out*. An app can also get a *black box*, so that others see
that something is there. The choice holds for all captures. A pill or an app can suggest that it is private, but the user decides.

Nothing changes on the user's own screen, or for a screen reader.

## Why it is hard

The bar with all its pills and cards is a single layer, as large as the screen. Hyprland can hide a whole layer from captures, but not a part of
one. Its rule `no_screen_share` paints the whole layer black, and that is the whole screen. The plugin leaves the whole layer out instead.

So the bar has to tell the plugin about parts of its layer. The picture and the message go to Hyprland on different ways, so one can come before the
other. If the bar said what is private, a late message would show something private for one frame.

## The bar says what may be shown

The bar therefore says the opposite: **which parts of its layer captures may show.** Everything else in the layer is left out. A message that is late,
lost or wrong can then only hide too much.

| What happens | What a capture shows |
|---|---|
| A private card opens where there was nothing | Nothing of it. That place was never one that may be shown, so nothing has to be said |
| A private card grows or moves | The same |
| A shown card opens | It may be missing for a frame or two |
| Something private comes where something shown was | Nothing of it, because of the order below |

Only the last case depends on time. It happens when a pill changes place, or when a private card opens over a shown one. The bar follows two rules:

1. **Take away first.** Before the bar draws something private in a place that may be shown, it takes that place away and waits for the answer. If no
   answer comes, it leaves the private part out of that frame, and tries again in the next.
2. **Give back last.** When something private has left a place, the bar waits until Hyprland has shown a frame without it. Only then does it say that
   the place may be shown. Wayland's frame callback tells when.

A shown card that grows is named at once with the size that it will get. There is nothing in the rest of that area, so the bar doesn't have to send a
message for each frame of the movement.

## The command

The plugin also works without ostrobar. It uses Hyprland's own rule, and adds one command:

```sh
hyprctl captureparts <layer> [x,y,width,height …]
```

| Command | What it does |
|---|---|
| `hyprctl captureparts <layer> 0,0,300,30 900,0,80,30` | Captures show these two parts of the layer, and nothing else of it |
| `hyprctl captureparts <layer>` | Captures show nothing of the layer |
| `hyprctl captureparts <layer> forget` | Hyprland's rule decides again |
| `hyprctl captureparts` | Shows what holds now, as JSON. A program can see from this that the plugin is there |

`<layer>` is the address that `hyprctl layers` shows. A program can also name its own layer, as `<process id>:<number of its wl_surface>`, since it doesn't
know the address.

The numbers are the layer's own pixels, before the screen's scale. The plugin multiplies them by the scale and rounds inwards, so that nothing outside a
part comes along. They follow the layer if it moves. While Hyprland itself changes the layer's size, nothing of it is shown. Each layer belongs to one screen,
so several screens need nothing more.

An app is marked with Hyprland's window rules. `no_screen_share` alone gives the black box. With the tag `left-out-of-captures` too, the plugin leaves the
window out:

```lua
hl.window_rule({ match = { class = "^example$" }, no_screen_share = true, tag = "+left-out-of-captures" })
```

## When something goes wrong

| What | Then |
|---|---|
| The plugin isn't there, or was built for another Hyprland | Hyprland's black box. For the bar this is the whole screen, so ⚙ says so when you choose |
| The bar hasn't said anything yet | The whole layer is left out |
| The message has numbers that aren't numbers, too many parts, or a size below zero | An error is the answer, and nothing of the layer is shown |
| The layer isn't there | An error is the answer, and nothing is remembered |
| The layer closes, or the bar ends | What was said about it is forgotten |
| Hyprland reads its config again and forgets the rule | The plugin still leaves out a layer that it has been told about, until the bar has sent the rule again |
| The bar hangs | What was said last still holds, and the picture doesn't change either |

The bar always sets Hyprland's rule first and removes it last. The parts can only make an exception from the rule.

A program that may talk to Hyprland can remove the rule itself, so the command gives nobody more power than they had. It doesn't protect against programs
that the user runs. It protects against showing something by mistake.

## How the plugin draws

A capture of a screen where something is left out is drawn once more, without it. Hyprland does the same for a capture of a workspace. The plugin draws the
shown parts of a layer at the layer's usual place in that drawing, cut to those parts. Nothing is joined from two pictures, so the two can't be from
different moments. Small windows of the layer, such as an open drop-down list, are left out.

For a capture of an area, the plugin first draws the whole screen like this, and then copies the area from it. If that can't be made, the picture is black.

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
- A word that isn't one of the choices leaves the thing out, and ⚠ tells about it. The user has tried to hide something.
- Under `apps`, the name is the class of the app's windows. `passwordPrompts` stands for all windows that ask for a password.
- The names of windows are only taken from a program's own source or desktop file, and the source is written beside each in `crates/core/src/captures.rs`. The page in ⚙ says which
  of them it recognises among the windows open now. A program that has several names, such as one for X11, is hidden under all of them.
- A pill suggests that it is private with `"private": true` in its `<Name>Config.json`. For apps, the bar has a short list, with password managers and windows that ask
  for a password. **A suggestion changes nothing by itself.** Without the plugin, a single private pill turns the whole screen black in every screenshot, and nobody
  should get that without having chosen it. ⚙ marks what is suggested in words, and one button follows all suggestions.
- Before a recording starts, the capture card says in words what is left out.

## What has to be tried first

Whether it holds for cards that move. A small program opens a layer where a private area moves, grows, and changes place with a shown one, by the two rules above.
A second program captures the screen without pause, and looks at every pixel of every frame for the private area's colour. The test must find that colour when the
first program breaks one of the rules, or it proves nothing.
