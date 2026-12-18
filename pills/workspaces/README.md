# workspaces

The compositor's workspaces, a tab each, on every screen: numbered ones first, then named ones, then special ones.
Each shows its icon and name. ◉: on a screen. The one you're on has the focused colour; one with a window asking for
attention shows ⚠ in the urgent colour.

- **A click** goes there. **The wheel** steps to the one before or after, special ones left out.
- **Hovering** one that isn't on a screen shows its windows; a click on one goes to it. **A right click** keeps that
  card open. `"preview": false`: no card.
- `"hidden"`: workspaces left out, by name (`"special:music"`).

Not yet: the apps' own icons in the card, and its pictures of the windows (the QML bar's right click).

Needs a compositor the bar knows: Hyprland.
