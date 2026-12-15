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
    id: root
    // the automations run whether or not a pill shows them (config.json "automations")
    readonly property bool automations: Automations.on
    readonly property bool captures: Captures.splitPopups
    // and so does the watch on what's installed (apps for the theme, pills' packages: Installs.qml)
    readonly property int installs: Installs.apps.length + Installs.pills.length
    // and the list of pill folders there, which Quickshell needs to find them (Pillset.qml)
    readonly property int pillset: Pillset.present.length
    // and sharing between pills and from outside (its `share` IPC, the bar's own receivers: Share.qml)
    readonly property int share: Share.changes
    // and the pills' services kept without them on the bar (config.json "services": Services.qml)
    readonly property int services: Services.started.length
    // and what the bar asks of the compositor (its windows not animated as they resize: Compositor.qml)
    readonly property string compositor: Compositor.name
    Variants {
        id: bars
        // every monitor, unless config.json says  "monitors": { "<name>": false }; one bar per edge
        // it has rows for ("top", "bottom": Config.edgesFor). As "<monitor> <edge>" strings, so a
        // config change that keeps them keeps the bars (new objects would make them anew)
        model: Quickshell.screens.filter(s => Config.wantsBar(s.name))
                                 .reduce((all, s) => all.concat(Config.edgesFor(s.name).map(e => `${s.name} ${e}`)), [])
        delegate: Bar { id: bar; onNavHandOver: dir => root.handOver(bar, dir) }
    }

    // Where every segment is, for tests (so a test finds the bell or the weather pill
    // whatever the layout):  qs -p ~/.config/quickshell/ostrobar ipc call bar pills
    // → JSON: [{ screen, type, text, x, y, width, height, card, peek }], x/y on the whole desktop
    // a screen's bars in the order the keyboard goes through them (F6): top, the sides, bottom
    function barsOn(screen) {
        const order = ["top", "left", "right", "bottom"];
        return bars.instances.filter(b => b.screen === screen).sort((a, b) => order.indexOf(a.edge) - order.indexOf(b.edge));
    }
    // F6 / Shift+F6 in a bar's navigation: on to the next (previous) bar on its screen
    function handOver(from, dir) {
        const list = barsOn(from.screen);
        if (list.length < 2) return;
        const to = list[(list.indexOf(from) + dir + list.length) % list.length];
        from.nav.stopNav();
        to.nav.startNav();
    }
    // where a bar's window is on the desktop: from its screen's corner, at its edge (a side bar
    // between the top and bottom bars there, if any)
    // (pills(): the badges on show in a pill, Badge: a side bar's counts, dots, the lock key's lock)
    function badgesIn(item) {
        let n = 0;
        for (const c of item.children ?? []) {
            if (c.visible === false) continue;
            if (c.marking !== undefined && c.counting !== undefined) n++;
            n += badgesIn(c);
        }
        return n;
    }
    function barAt(b) {
        const sx = b.screen?.x ?? 0, sy = b.screen?.y ?? 0, sw = b.screen?.width ?? 0, sh = b.screen?.height ?? 0;
        const below = bars.instances.filter(o => o.screen === b.screen && o.edge === "bottom").reduce((m, o) => Math.max(m, o.barThick), 0);
        return b.edge === "bottom" ? { x: sx, y: sy + sh - b.height }
             : b.vertical ? { x: b.edge === "right" ? sx + sw - b.width : sx, y: sy + sh - below - b.height }
             : { x: sx, y: sy };
    }
    // a change on disk (an update, a merge, your edit): the bar starts again, or reloads (config "reload")
    Reloads {}
    // ostrobar's own updates: looked for twice a day, offered in a notification (config "checkUpdates")
    BarUpdates {}
    IpcHandler {
        target: "bar"
        // the keyboard to the bar on the focused monitor, or back (Super+B; Bar.qml)
        // → what it did: "on <monitor> <pill>" or "off" (for tests)
        // (a screen with more than one bar: on the first of them, top before the sides; F6 to the others)
        function nav(): string {
            const here = root.barsOn(Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? null);
            const on = here.some(b => b.navActive);
            for (const b of bars.instances) b.nav.stopNav();
            if (on || !here.length) return "off";
            here[0].nav.startNav();
            return here[0].navActive ? `on ${here[0].screen.name} ${here[0].navPill?.objectName ?? "?"}` : "off";
        }
        // straight to a pill (its name, as `pills` lists it; the first of that name on the focused monitor),
        // the navigation turned on if it's off (for tests: devtools/check-pill.py) → as nav(), or "no pill …"
        function navTo(name: string): string {
            for (const b of bars.instances) {
                if (b.screen?.name !== Hyprland.focusedMonitor?.name) continue;
                const p = b.nav.navList().find(x => x.objectName === name);
                if (!p) return `no pill ${name}`;
                if (!b.navActive) b.nav.startNav();
                b.nav.navFocus(p);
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
                           backtab: Qt.Key_Backtab, home: Qt.Key_Home, end: Qt.Key_End, pageUp: Qt.Key_PageUp, pageDown: Qt.Key_PageDown,
                           f6: Qt.Key_F6, "shift+f6": -6 };
            for (const b of bars.instances.slice()) {
                if (!b.navActive) continue;
                if (keys[key] !== undefined) b.nav.navKey(keys[key]);
                else if ((key.startsWith("key:") || key === "delete") && b.navLevel !== "bar" && b.navPill?.open) {
                    const ch = key.slice(4);
                    const code = key === "delete" ? Qt.Key_Delete : ch === "?" ? Qt.Key_Question : Qt.Key_A + ch.toUpperCase().charCodeAt(0) - 65;
                    b.navPill.keyPressed({ key: code, text: key === "delete" ? "" : ch, modifiers: 0, accepted: false });
                    Qt.callLater(b.nav.navResync);
                }
                else if (key.startsWith("type:")) { if (!b.nav.navType(key.slice(5)) && b.navLevel === "typing") b.navItem.insert(b.navItem.cursorPosition, key.slice(5)) }
                if (!b.navActive) {
                    // (F6: on another bar now; say where)
                    const to = root.barsOn(b.screen).find(o => o.navActive);
                    return to ? `${to.edge} bar: ${to.navPill?.objectName ?? "?"} says "${to.nav.navSpoken()}"` : "off";
                }
                const it = b.navItem;
                const what = !it ? "" : b.nav.isSlider(it) ? ` slider=${it.value ?? it.v ?? ""}` : b.nav.isField(it) ? ` field="${it.text}"` : ` button@${Math.round(it.mapToItem(null, 0, 0).x)},${Math.round(it.mapToItem(null, 0, 0).y)} ${Math.round(it.width)}x${Math.round(it.height)} in ${String(it.parent).replace(/\(0x[0-9a-f]+\)/, "")}`;
                // (#n: its place in the card's reading order, the same however the card has scrolled)
                const n = it ? ` #${b.nav.navElements().indexOf(it)}` : "";
                return `${b.navPill?.objectName ?? "?"} ${b.navLevel}${b.nav.navOpened ? " (pinned)" : ""}${what}${n} says "${b.nav.navSpoken()}"`;
            }
            return "off";
        }
        // what a screen reader hears for each element of the open card (keyboard navigation on): one per
        // line, "(silent)" for one with nothing to say (for tests: tests/README.md)
        function navAudit(): string {
            for (const b of bars.instances) {
                if (!b.navActive || !b.navPill?.open) continue;
                if (!b.nav.navElements().length) return "(no stops: ↓ reads it) " + (b.navPill.accessibleSummary || Accessibility.textOf(b.navPill.view));
                const groups = [];
                return b.nav.navElements().map(e => {
                    const t = Accessibility.spoken(e);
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
                        // its rectangle in the window (both corners: a side bar's is turned), then on the desktop
                        const p = s.mapToItem(null, 0, 0), q = s.mapToItem(null, s.width, s.height);
                        const at = root.barAt(b);
                        out.push({ screen: b.screen?.name ?? "", type: s.objectName || "?", text: s.text ?? "", name: s.accessibleName ?? "",
                                   x: Math.round(at.x + Math.min(p.x, q.x)), y: Math.round(at.y + Math.min(p.y, q.y)),
                                   width: Math.round(Math.abs(q.x - p.x)), height: Math.round(Math.abs(q.y - p.y)),
                                   card: s.peek !== undefined, peek: !!s.hasPeek, pinned: !!s.pinned,
                                   // (a side bar: its text kept, or its name's first letter shown, Glyph)
                                   sideText: s.sideText === true, bare: s.bare === true, folded: s.folded === true,
                                   badges: root.badgesIn(s) });
                        if (g.cardShown && g.current === s) {   // its open card, on the screen (still_test.sh)
                            // (beside a side bar: its own frame; both corners, as a side bar's stage is turned)
                            const c = g.card.frame, q = c.mapToItem(null, 0, 0), e = c.mapToItem(null, c.width, c.height);
                            out[out.length - 1].open = { x: Math.round(at.x + Math.min(q.x, e.x)), y: Math.round(at.y + Math.min(q.y, e.y)),
                                                          width: Math.round(Math.abs(e.x - q.x)), height: Math.round(Math.abs(e.y - q.y)) };
                        }
                    }
            return JSON.stringify(out);
        }
    }
}
