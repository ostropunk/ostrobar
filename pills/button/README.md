# Buttons (`button`)

Buttons that run your commands, and switches that turn things on and off. Make as many as you like.

## Add a button

Open ⚙ → **Pills** → **Buttons**. If it isn't on the bar yet, you find it under **More pills**.

1. Press **Add one** at the top, and choose where on the bar it should be.
2. Fill in its settings.

| Setting | What it does |
|---|---|
| **Place on the bar** | Which part of the bar it is in |
| **Id** | A short word that tells it apart from the others |
| **Name** | What it is called. Without a name, the id is used |
| **Icon** | The name of an icon in `themes/base.json`, or an emoji |
| **On** | The command for a click, or for turning on |
| **Off** | The command for turning off |
| **Check** | A command that succeeds while the thing is on |
| **Seconds between checks** | How often the switch checks, from 1 to 3600. The default is 10 |

Every button needs a place on the bar. If you choose **Nowhere**, ⚙ warns you first. If you go ahead, the button is removed from your
settings, with its commands.

## A button or a switch

- With only **On**, it is a button. Each click runs the command.
- With **Off** too, it is a switch. It is bright while it is on.
- With **Check** too, the switch shows how things really are, even if something else turned them on or off.

When you click a switch, this happens:

1. It runs the check, to see how things are now.
2. It runs **On** or **Off**, whichever is right.
3. It runs the check again.

While you are away, and while the screens are off, the check isn't run. It is run at once when you come back.

Without a check, the switch only remembers what you clicked last, and it is off each time the bar starts.

## In the settings file

Each button is written where it is on the bar, in `~/.config/ostrobar/config.json`. Keep your other pills in the list:

```json
{ "bar": { "right": [
    { "button": { "id": "files", "name": "Files", "icon": "📁", "on": "nautilus" } },
    { "button": {
        "id": "service",
        "name": "My service",
        "on": "systemctl --user start my-service",
        "off": "systemctl --user stop my-service",
        "check": "systemctl --user is-active my-service"
    } },
    "clock"
] } }
```

If something is wrong with a button, ⚠ on the bar tells you:

- It has no id, or the same id as another one. ⚠ can give it a free one.
- A setting is misspelled. If it is close to a real one, ⚠ can correct it.
- It is written outside the bar's rows. ⚠ can put it on the bar, or remove it.
- A command is refused, or there is an **Off** without an **On**. ⚠ can open the settings, where you change it.

Nothing in your file changes until you press one of those buttons.

## Dangerous commands

- **`sudo` and `pkexec` don't work.** They don't work inside your scripts either, or in a terminal that you open from a button. A command can still ask a system service to do something, and the system may then ask you for your password.
- **Commands that would destroy a lot are refused.** Such commands delete your home folder or a system folder, format a disk, or run a script straight from the internet. ⚠ on the bar shows what was refused. If it was the check, the switch works
  as if it had none.

This protects you from mistakes, but it can't stop everything. A button can still delete your own files, and the bar doesn't look inside
the scripts that you run. Only use commands that you understand.

## Good to know

- You can use anything that `sh` can run: a program, a script, or several commands with `;` between them.
- A command has no terminal, so it can't ask you for anything.
- While a switch's command is running, a new click does nothing for the first five seconds.
- If a command fails within five seconds, you get a notification.
- If a switch's command fails, the switch goes back to how it was.
- A check that takes longer than ten seconds counts as off.
- To run a command when you start and stop playing a game, use [a mode](../../docs/how-to/bar-modes.md) instead.

## What it needs

- `notify-send`, from libnotify, to tell you when a command fails
- `setpriv`, from util-linux, which is already part of your system
