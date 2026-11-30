//@ pragma UseQApplication
// crisp hinted text like GTK/waybar instead of Qt's distance-field rendering
//@ pragma NativeTextRendering
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import qs.elements

// ostrobar — a themeable Quickshell bar for Hyprland, built from pills (see README.md).
// run:  qs -p ~/.config/quickshell/ostrobar
ShellRoot {
    // the rules run whether or not a pill shows them (config.json "rules")
    readonly property bool rules: Rules.on
    readonly property bool captures: Captures.splitPopups
    // and so does the watch on what's installed (apps for the theme, pills' packages: Installs.qml)
    readonly property int installs: Installs.apps.length + Installs.pills.length
    Variants {
        id: bars
        // every monitor, unless config.json says  "monitors": { "<name>": false }; one bar per edge
        // it has rows for ("top", "bottom": Config.edgesFor). As "<monitor> <edge>" strings, so a
        // config change that keeps them keeps the bars (new objects would make them anew)
        model: Quickshell.screens.filter(s => Config.wantsBar(s.name))
                                 .reduce((all, s) => all.concat(Config.edgesFor(s.name).map(e => `${s.name} ${e}`)), [])
        delegate: Bar {}
    }

    // Where every segment is, for tests (so a test finds the bell or the weather pill
    // whatever the layout):  qs -p ~/.config/quickshell/ostrobar ipc call bar pills
    // → JSON: [{ screen, type, text, x, y, width, height, card, peek }], x/y on the whole desktop
    IpcHandler {
        target: "bar"
        // the keyboard to the bar on the focused monitor, or back (Super+B; Bar.qml)
        // → what it did: "on <monitor> <pill>" or "off" (for tests)
        function nav(): string {
            let out = "off";
            for (const b of bars.instances) {
                if (b.screen?.name === Hyprland.focusedMonitor?.name) {
                    b.toggleNav();
                    if (b.navActive) out = `on ${b.screen.name} ${b.navPill?.objectName ?? "?"}`;
                } else b.stopNav();
            }
            return out;
        }
        // straight to a pill (its name, as `pills` lists it; the first of that name on the focused monitor),
        // the navigation turned on if it's off (for tests: devtools/check-pill.py) → as nav(), or "no pill …"
        function navTo(name: string): string {
            for (const b of bars.instances) {
                if (b.screen?.name !== Hyprland.focusedMonitor?.name) continue;
                const p = b.navList().find(x => x.objectName === name);
                if (!p) return `no pill ${name}`;
                if (!b.navActive) b.startNav();
                b.navFocus(p);
                return `on ${b.screen.name} ${name}`;
            }
            return "no bar on the focused monitor";
        }
        // a key while it's on, as if pressed (for tests): navKey("left" | "right" | "up" | "down" |
        // "space" | "enter" | "esc" | "tab" | "backtab" | "home" | "end" | "pageUp" | "pageDown" | "type:<text>" |
        // "key:<character>" (a key the card uses itself: "key:c", "key:?") | "delete")
        // → where it is afterwards: "<pill> <level> [<element>] says "<what a screen reader hears>"", or "off".
        // (A move inside a group, the calendar's days, lands a moment later: "none" then reads it.)
        function navKey(key: string): string {
            const keys = { left: Qt.Key_Left, right: Qt.Key_Right, up: Qt.Key_Up, down: Qt.Key_Down,
                           space: Qt.Key_Space, enter: Qt.Key_Return, esc: Qt.Key_Escape, tab: Qt.Key_Tab,
                           backtab: Qt.Key_Backtab, home: Qt.Key_Home, end: Qt.Key_End, pageUp: Qt.Key_PageUp, pageDown: Qt.Key_PageDown };
            for (const b of bars.instances) {
                if (!b.navActive) continue;
                if (keys[key] !== undefined) b.navKey(keys[key]);
                else if ((key.startsWith("key:") || key === "delete") && b.navLevel !== "bar" && b.navPill?.open) {
                    const ch = key.slice(4);
                    const code = key === "delete" ? Qt.Key_Delete : ch === "?" ? Qt.Key_Question : Qt.Key_A + ch.toUpperCase().charCodeAt(0) - 65;
                    b.navPill.keyPressed({ key: code, text: key === "delete" ? "" : ch, modifiers: 0, accepted: false });
                    Qt.callLater(b.navResync);
                }
                else if (key.startsWith("type:")) { if (!b.navType(key.slice(5)) && b.navLevel === "typing") b.navItem.insert(b.navItem.cursorPosition, key.slice(5)) }
                if (!b.navActive) return "off";
                const it = b.navItem;
                const what = !it ? "" : b.isSlider(it) ? ` slider=${it.value ?? it.v ?? ""}` : b.isField(it) ? ` field="${it.text}"` : ` button@${Math.round(it.mapToItem(null, 0, 0).x)},${Math.round(it.mapToItem(null, 0, 0).y)} ${Math.round(it.width)}x${Math.round(it.height)} in ${String(it.parent).replace(/\(0x[0-9a-f]+\)/, "")}`;
                // (#n: its place in the card's reading order, the same however the card has scrolled)
                const n = it ? ` #${b.navElements().indexOf(it)}` : "";
                return `${b.navPill?.objectName ?? "?"} ${b.navLevel}${b.navOpened ? " (pinned)" : ""}${what}${n} says "${b.navSpoken()}"`;
            }
            return "off";
        }
        // what a screen reader hears for each element of the open card (keyboard navigation on): one per
        // line, "(silent)" for one with nothing to say (for tests: tests/README.md)
        function navAudit(): string {
            for (const b of bars.instances) {
                if (!b.navActive || !b.navPill?.open) continue;
                if (!b.navElements().length) return "(no stops: ↓ reads it) " + (b.navPill.accessibleSummary || A11y.textOf(b.navPill.view));
                const groups = [];
                return b.navElements().map(e => {
                    const t = A11y.spoken(e);
                    // (a group's members, the calendar's days: "{group N}", one Tab stop together)
                    const g = e.navGroup !== undefined && e.navGroup !== null ? ` {group ${groups.indexOf(e.navGroup) < 0 ? groups.push(e.navGroup) - 1 : groups.indexOf(e.navGroup)}}` : "";
                    return (t || "(silent)") + `   [${String(e).replace(/\(0x[0-9a-f]+\)/, "")} in ${String(e.parent).replace(/\(0x[0-9a-f]+\)/, "")}]` + g;
                }).join("\n");
            }
            return "no open card (bar nav, then into a card)";
        }
        function pills(): string {
            const out = [];
            for (const b of bars.instances)
                for (const g of b.boxes)
                    for (const s of g.tabs) {
                        const p = s.mapToItem(null, 0, 0);
                        out.push({ screen: b.screen?.name ?? "", type: s.objectName || "?", text: s.text ?? "",
                                   x: Math.round((b.screen?.x ?? 0) + p.x), y: Math.round((b.screen?.y ?? 0) + (b.flipped ? (b.screen?.height ?? 0) - b.height : 0) + p.y),
                                   width: Math.round(s.width), height: Math.round(s.height),
                                   card: s.peek !== undefined, peek: !!s.hasPeek });
                        if (g.cardShown && g.current === s) {   // its open card, on the screen (still_test.sh)
                            const c = g.card.card, q = c.mapToItem(null, 0, 0);
                            out[out.length - 1].open = { x: Math.round((b.screen?.x ?? 0) + q.x), width: Math.round(c.width) };
                        }
                    }
            return JSON.stringify(out);
        }
    }
}
