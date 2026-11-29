pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// Bar modes: another bar while something's going on (config.json "modes"). A mode turns on while
// one of its windows is on a screen (on a monitor's workspace, or its open special workspace), or
// anywhere with "background": true, and off again when none is; or by hand (`ipc call mode set
// game`, `… set off`, `… auto`). `ipc call mode toggle` (a key): the mode on now off, until its
// windows are gone (then the windows decide again: the next game turns it on); none on: back to
// what the windows say.
//   "modes": {
//       "game": {
//           "when": { "apps": ["^steam_app_", "gamescope"], "titles": ["Big.?Picture"], "background": true },
//           "bar": { "right": ["notification", "capture", "sound"] },   // its rows; false: no bar
//           "overlay": true                                              // over fullscreen windows too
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
    // the mode on now ("" for none), and its settings
    readonly property string active: forced === "off" ? "" : forced !== "" && modes[forced] ? forced : byWindows
    readonly property var mode: active ? modes[active] : null
    // its bar: rows ({ "left": … } or edges), false for none, null when no mode is on
    readonly property var bar: mode ? (mode.bar === false ? false : (mode.bar && typeof mode.bar === "object" ? mode.bar : {})) : null
    readonly property bool overlay: mode?.overlay === true
    // switched off by hand (the key) while its windows were there: once they're gone, the windows decide again
    onByWindowsChanged: if (forced === "off" && byWindows === "") forced = ""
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
        background: modes[name]?.when?.background === true
    })).filter(t => t.apps.length || t.titles.length)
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
    readonly property string byWindows: {
        if (!triggers.length) return "";
        const all = Hyprland.toplevels.values;
        const onScreen = all.filter(t => t.workspace && shown.has(t.workspace.name));
        for (const t of triggers)
            for (const w of t.background ? all : onScreen) {
                const cls = w.wayland?.appId ?? w.lastIpcObject?.class ?? "", title = w.title ?? "";
                if (t.apps.some(re => re.test(cls)) || t.titles.some(re => re.test(title))) return t.name;
            }
        return "";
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
        // (a key) the mode on now off, until its windows are gone; none on: the windows decide again
        function toggle(): string {
            root.forced = root.active ? "off" : "";
            return root.active || "none";
        }
    }
}
