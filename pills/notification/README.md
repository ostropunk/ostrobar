# Notifications (`notification`)

Shows new notifications as they arrive, and lists earlier ones under a bell.

## Use it

- **Click the bell** to see the list.
- **Click a notification** to open it and go to its app.
- **Close a notification** with ×, a right-click or the Delete key.
- **Reply** directly in the notification, if the app allows it. Enter sends, and Esc cancels.
- **Do not disturb:** click the bell with the middle button. Only critical notifications then pop up.

New notifications pop up under the bell on the screen you are using. At most four are shown at a time, and "+2" means that there are two more. They stay a few
seconds, or as long as you point at one or write a reply. Critical ones stay until you close them.

While the list is open, nothing in it moves. New notifications are added at the end, and closed ones turn grey.

If your phone and your computer tell you the same thing within 10 minutes, it is shown as one notification.

The last 100 notifications are saved, so they are still there after a restart. To delete them, choose ⚙ → **Privacy** → **Forget everything**.

There are also [commands](../../docs/reference/commands.md#the-pills).

## Without the bell

If there is no bell on the screen, notifications pop up in the top right corner. To never have a bell, add the pill as a
[background service](../../docs/how-to/pills-together.md#share-without-showing-the-pill).

## Show some notifications in another place

You can make groups, called **streams**, that pop up somewhere else on the screen. This one puts chat messages in the bottom left corner:

```json
{ "notification": { "popupGroups": [
    { "name": "chat", "apps": ["discord", "twitch"], "where": { "screen": "DP-1", "corner": "bottom-left", "x": 40, "y": 40 } },
    { "name": "rest" }
] } }
```

A notification goes to the first group that fits. If none does, it pops up under the bell.

| Setting | What to write |
|---|---|
| `name` | Any name, with letters, digits and `-` |
| `apps` | Names of apps. Leave it out for all apps |
| `urgency` | `"low"`, `"normal"` or `"critical"`. Leave it out for all |
| `where` | `screen`, `corner`, and the distance from the corner in pixels, `x` and `y`. Without `screen`, it is the one you are using. Leave out `where` to show them under the bell |
| `aboveFullscreen` | `true` shows them on top of fullscreen windows |
| `captured` | `false` keeps them out of screenshots and recordings, and `true` includes them. Leave it out to follow the setting for the whole bar |

## Together with other pills

With `notification.doNotDisturb` turned on, [automations](../../docs/how-to/automations.md) can turn do not disturb on and off.
[More about sharing](../../docs/how-to/pills-together.md).

## Settings

Change these under ⚙ → **Pills**, or in `config.json`: `{ "notification": { "popupSeconds": 10 } }`.

| Setting | Default | What it does |
|---|---|---|
| `popupSeconds` | `6` | How many seconds a popup stays on the screen |
| `announce` | `true` | Lets a screen reader read each new notification |
| `popupGroups` | one, for all | Groups with a place of their own. See above |

## If the bell shows ⚠

Only one program can receive notifications. ⚠ means that another program does it, such as mako, dunst or swaync. The card says which. Close that program, and the bell
takes over.

## What it needs

- `wl-clipboard`, to reply in Signal. The reply is pasted into Signal's window for you, as Signal doesn't take replies any other way
