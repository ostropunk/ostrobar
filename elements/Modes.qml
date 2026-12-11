pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// Bar modes: another bar while something's going on (config.json "modes"). A mode turns on while
// one of its windows is on a screen (on a monitor's workspace, or its open special workspace), or
// anywhere with "background": true, and off again when none is; or while an automation with its
// "mode" holds (Automations.qml; the windows win over it); or by hand (`ipc call mode set
// game`, `… set off`, `… auto`). A key per mode: `ipc call mode toggle <name>` ("" for the first
// with an "open"). Its mode on: off, until its windows are gone (then the windows decide again:
// the next game turns it on). Not on: back to what the windows say, and to the mode's window (its
// "apps" before its "titles": a game before Big Picture), or, with none, its "open" started and
// its window shown once it's there. A mode without "when" is turned on by the key itself (and off
// again by it). For any mode.
//   "modes": {
//       "game": {
//           "when": { "apps": ["^steam_app_", "gamescope"], "titles": ["Big.?Picture"], "steam": true, "background": true },
//           "bar": { "right": ["notification", "capture", "sound"] },   // its rows; false: no bar; left out: the bar as it is
//           "overlay": true,                                             // over fullscreen windows too
//           "open": "steam steam://open/bigpicture",                    // what the key starts
//           "notifications": { "popups": ["discord"], "bell": ["discord", "signal"], "critical": true }
//       }
//   }
// While a mode is on, the bars are made from its rows: every pill not in them goes (and with it its
// memory and polling), and comes back when the mode ends. "apps" are window classes, "titles" window
// titles, both case-insensitive patterns. The first mode (in the file's order) whose windows are
// there wins.
Singleton {
    id: root

    readonly property var modes: { const m = Config.data.modes; return m && typeof m === "object" && !Array.isArray(m) ? m : {} }
    property string forced: ""              // set by hand: a mode's name, "off" (none), "" (by the windows)
    // an automation's "mode" (Automations.qml): on while it holds, unless the windows ask for one
    property string byAutomation: ""
    // the mode on now ("" for none), and its settings: by hand, else by the windows, else by an automation
    readonly property string active: forced === "off" ? "" : forced !== "" && modes[forced] ? forced
                                   : byWindows || (modes[byAutomation] ? byAutomation : "")
    readonly property var mode: active ? modes[active] : null
    // its bar: rows ({ "left": … } or edges), false for none; null when no mode is on, or it leaves
    // the bar as it is (no "bar": a mode only for, say, notifications)
    readonly property var bar: mode ? (mode.bar === false ? false : (mode.bar && typeof mode.bar === "object" ? mode.bar : null)) : null
    readonly property bool overlay: mode?.overlay === true
    // switched off by hand (the key) while its windows were there: once they're gone, the windows decide again
    onActiveChanged: console.log(`modes: ${active || "none"}${forced ? " (by hand)" : ""}`)

    // ── which mode the windows ask for ──
    function patterns(list, what) {
        const out = [];
        for (const p of Array.isArray(list) ? list : []) {
            try { out.push(new RegExp(String(p), "i")) }
            catch (e) { console.warn(`modes: "${p}" (${what}) isn't a pattern`) }
        }
        return out;
    }
    readonly property var triggers: Object.keys(modes).map(name => ({
        name: name,
        apps: patterns(modes[name]?.when?.apps, name),
        titles: patterns(modes[name]?.when?.titles, name),
        background: modes[name]?.when?.background === true,
        steam: modes[name]?.when?.steam === true
    })).filter(t => t.apps.length || t.titles.length || t.steam)

    // "steam": true: windows of a game Steam started, whatever their class (a native game has its own,
    // "Slay the Spire 2"; only Proton's are steam_app_…): its process has SteamGameId. Read again
    // whenever windows come or go (their addresses, without 0x). By the windows there, not their
    // count: Steam's "Starting…" window closes as the game's opens, and the count stays the same.
    // A window comes before it's shown, and hyprctl lists it only once it is: read again until
    // hyprctl has every window (for a while)
    property var steamWindows: []
    readonly property bool wantsSteam: triggers.some(t => t.steam)
    readonly property string windowSet: Hyprland.toplevels.values.map(w => String(w.address).replace(/^0x/, "")).join(" ")
    property int steamTries: 0
    onWindowSetChanged: if (wantsSteam) { steamTries = 0; steamCheck.restart() }
    onWantsSteamChanged: if (wantsSteam) { steamTries = 0; steamCheck.restart() }
    Timer { id: steamCheck; interval: 300; onTriggered: if (!steamProc.running) steamProc.running = true }
    Process {
        id: steamProc
        // each window: its address, and 1 when Steam started it
        command: ["sh", "-c", "hyprctl clients -j | jq -r '.[] | \"\\(.address) \\(.pid)\"' | while read -r a p; do "
                 + "s=0; grep -qsz '^SteamGameId=' /proc/$p/environ && s=1; echo \"${a#0x} $s\"; done"]
        stdout: StdioCollector { onStreamFinished: {
            const rows = text.split("\n").filter(s => s).map(s => s.split(" "));
            root.steamWindows = rows.filter(r => r[1] === "1").map(r => r[0]);
            const listed = new Set(rows.map(r => r[0]));
            if (root.windowSet.split(" ").some(a => a && !listed.has(a)) && ++root.steamTries < 40) steamCheck.restart();
        } }
    }
    // the workspaces on a screen: each monitor's, and its open special one
    readonly property var shown: {
        const s = new Set();
        for (const m of Hyprland.monitors.values) {
            if (m.activeWorkspace) s.add(m.activeWorkspace.name);
            const sp = m.lastIpcObject?.specialWorkspace?.name;
            if (sp) s.add(sp);
        }
        return s;
    }
    // a mode's windows (anywhere): its apps' first, then its titles' (a game before Big Picture)
    function windowsOf(t) {
        const all = Hyprland.toplevels.values, cls = w => w.wayland?.appId ?? w.lastIpcObject?.class ?? "";
        const app = w => t.apps.some(re => re.test(cls(w))) || (t.steam && steamWindows.includes(String(w.address).replace(/^0x/, "")));
        return all.filter(app).concat(all.filter(w => !app(w) && t.titles.some(re => re.test(w.title ?? ""))));
    }
    readonly property string byWindows: {
        if (!triggers.length) return "";
        Hyprland.toplevels.values;
        for (const t of triggers)
            if (windowsOf(t).some(w => t.background || (w.workspace && shown.has(w.workspace.name)))) return t.name;
        return "";
    }

    // ── the key: go to the mode (its window, or start it), or leave it ──
    property string awaiting: ""            // started by the key: show its window once it's there
    Timer { id: giveUp; interval: 30000; onTriggered: root.awaiting = "" }
    function focusWindow(w) { Hyprland.dispatch(`hl.dsp.focus({ window = "address:0x${w.address.replace(/^0x/, "")}" })`) }
    function goTo(name) {
        const t = triggers.find(x => x.name === name);
        const w = t ? windowsOf(t)[0] : null;
        if (w) { focusWindow(w); return true }
        return false;
    }
    onByWindowsChanged: {
        // switched off by hand (the key) while its windows were there: once they're gone, the windows decide again
        if (forced === "off" && byWindows === "") forced = "";
        if (awaiting && byWindows === awaiting) { goTo(awaiting); awaiting = "" }
    }
    function toggle(name) {
        const n = name && modes[name] ? name : (Object.keys(modes).find(k => modes[k]?.open) ?? Object.keys(modes)[0] ?? "");
        if (!n) return;
        if (active === n) { forced = triggers.some(t => t.name === n) ? "off" : ""; return }   // (by hand only: just off)
        forced = triggers.some(t => t.name === n) ? "" : n;      // a mode without "when": on by hand
        if (goTo(n)) return;
        const open = modes[n]?.open;
        if (typeof open === "string" && open) {
            Quickshell.execDetached(["sh", "-c", open]);
            awaiting = n; giveUp.restart();
        }
    }

    IpcHandler {
        target: "mode"
        // a mode by its name, "off" (none, whatever the windows), or "auto" (the windows decide)
        function set(name: string): string {
            if (name === "auto" || name === "") { root.forced = ""; return "auto: " + (root.active || "none") }
            if (name !== "off" && !root.modes[name]) return `no mode "${name}" (config.json "modes": ${Object.keys(root.modes).join(", ") || "none"})`;
            root.forced = name;
            return root.active || "none";
        }
        function get(): string { return (root.active || "none") + (root.forced ? " (by hand)" : "") }
        // (a key per mode) that mode on: off, until its windows are gone; not on: the windows decide
        // again, and to its window, or its "open" started ("" : the first mode with an "open")
        function toggle(name: string): string { root.toggle(name); return root.active || (root.awaiting ? `starting ${root.awaiting}` : "none") }
    }
}
