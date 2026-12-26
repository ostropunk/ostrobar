# If something is wrong

## When you see ⚠

| Where | What it means | What to do |
|---|---|---|
| By itself on the bar | Something is wrong in your settings, or a pill or a plugin has stopped | Click it. It says what is wrong. Often there is a button that corrects it |
| In the departures | There is a disruption, or the times are old | Click the pill to read more |
| In the bell | Another program shows your notifications | [Close that program](../../pills/notification/README.md#if-the-bell-shows-) |
| In the updates | The pill couldn't look for updates | Click the pill to see why |
| In the workspaces | A window there wants your attention | Go to that workspace |

`ostrobar config problems` shows the problems in your settings in a terminal.

## When something doesn't work

1. Look at the page of [the pill](../../pills/README.md). "What it needs" lists the programs that it uses.
2. Run `ostrobar log` to see messages from the bar and its pills.
3. Run `ostrobar restart` to restart the bar.

If that doesn't help, [report the fault](../../CONTRIBUTING.md#report-a-fault).
