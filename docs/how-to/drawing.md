# Draw on the screen

You can draw on the screen while you present or record a video: with a pen, arrows, boxes, a highlighter, text and numbered steps. The program
[wayscriber](https://github.com/devmobasa/wayscriber) does this. It is free, and works with or without ostrobar.

## Get started

1. Install wayscriber. On Arch, `wayscriber-bin` is in the AUR.
2. Start its service: `systemctl --user enable --now wayscriber.service`
3. In ⚙ → **Pills** → **Buttons**, press **Add one**. Write `wayscriber --daemon-toggle` at **On**, and leave **Off** empty.

Press the button to begin to draw, and Esc when you are done. F1 shows all keys. wayscriber has its own settings and is in English or Chinese.

## Others see the drawing, not the tools

With the [plugin for captures](../reference/setup.md#what-others-may-see), others don't see wayscriber's toolbar in screenshots, recordings and screen sharing. You still see it. What you draw is always shown, also when others see
[only the apps you choose](../reference/setup.md#show-only-the-apps-you-choose).

wayscriber draws some of its texts together with the drawing, so the plugin can't hide them. Turn them off in `~/.config/wayscriber/config.toml`:

```toml
[ui]
show_status_bar = false
show_floating_badge = false
show_onboarding_hints = false

[ui.toolbar]
show_zoom_chip = false
```

Menus and short messages that you open while you draw can still be seen.

wayscriber asks its website once a day whether there is a new version. To stop that, add `check = false` under `[updates]`.
