pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// KeyMap: which key does what, from your keys file (~/.config/ostrobar/keys.json; the presets in keys/).
// elements/scripts/keys.py makes it the first time (from keys/vim.json with config.json's "keyboardVim",
// else keys/arrows.json), adds the actions an update brings, and checks it: what's wrong shows with
// the config's problems (Config.problems). Here it's only read: KeyMap.action("bar", event) → the action
// a key press is ("bar.left"…), or "" when it's none. Until the file is there (the first start), and
// while it can't be read, the preset's keys (or the last good ones) hold.
//     KeyMap.action("bar", e)        KeyMap.keysOf("bar", "bar.left") → ["Left", "h"]
//     KeyMap.is(e, "mail.reply")     a pill's card key (its defaults: <Name>Config.json "keys")
//     KeyMap.setVim(true)            h / j / k / l as the arrows, written into your file (⚙)
Singleton {
    id: root

    readonly property string path: Config.configDir + "/keys.json"
    readonly property string preset: Config.keyboardVim ? "vim" : "arrows"
    property var data: ({})             // your file: part → action → [keys]
    property var problems: []           // keys.py check: [{ text, vars, line }]
    // a part's keys: yours, else its defaults (the bar's: the preset's; a pill's: its <Name>Config.json "keys",
    // there before keys.py has added them to your file)
    function keysFor(part) {
        const own = data[part];
        if (own && typeof own === "object" && !Array.isArray(own)) return own;
        return part === "bar" ? (presetData.bar ?? {}) : Config.pillKeys(part);
    }
    // part → { "shift+tab": action } (a key's one spelling: canon), made when first asked
    readonly property var lookup: { data; presetData; return ({}) }
    function lookupOf(part) {
        if (lookup[part]) return lookup[part];
        const keys = keysFor(part), out = {};
        for (const action in keys)
            for (const k of [].concat(keys[action] ?? [])) {
                const c = canonText(String(k));
                if (c && !(c in out)) out[c] = action;       // (twice: the first, as keys.py says)
            }
        lookup[part] = out;
        return out;
    }
    property var presetData: ({})

    function action(part, e) { return lookupOf(part)[canonEvent(e)] ?? "" }
    // whether the key press is this action ("mail.reply"): its part is the action's first word
    function is(e, action) { return action !== "" && root.action(action.split(".")[0], e) === action }
    function keysOf(part, action) { return [].concat(keysFor(part)[action] ?? []) }
    function setVim(on) { vimRun.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/keys.py"), "vim", on ? "on" : "off"]; vimRun.running = true }

    // ── a key's one spelling: the modifiers in order (Super, Ctrl, Alt, Shift), then the key in lower
    // case ("shift+tab", "h", "f6"); "" for one the bar can't name ──
    readonly property var mods: ["Super", "Ctrl", "Alt", "Shift"]
    readonly property var named: ({ [Qt.Key_Left]: "left", [Qt.Key_Right]: "right", [Qt.Key_Up]: "up", [Qt.Key_Down]: "down",
        [Qt.Key_Tab]: "tab", [Qt.Key_Backtab]: "tab", [Qt.Key_Return]: "return", [Qt.Key_Enter]: "enter", [Qt.Key_Space]: "space",
        [Qt.Key_Escape]: "escape", [Qt.Key_Backspace]: "backspace", [Qt.Key_Delete]: "delete", [Qt.Key_Home]: "home",
        [Qt.Key_End]: "end", [Qt.Key_PageUp]: "pageup", [Qt.Key_PageDown]: "pagedown", [Qt.Key_Insert]: "insert" })
    function canonText(k) {
        const parts = k === "+" ? ["+"] : k.endsWith("++") ? k.slice(0, -2).split("+").filter(p => p).concat(["+"]) : k.split("+");
        const key = parts.pop();
        if (!key || parts.some(m => !mods.includes(m))) return "";
        return mods.filter(m => parts.includes(m)).concat([key.toLowerCase()]).join("+");
    }
    function canonEvent(e) {
        const m = e.modifiers;
        const held = { Super: !!(m & Qt.MetaModifier), Ctrl: !!(m & Qt.ControlModifier), Alt: !!(m & Qt.AltModifier),
                       Shift: !!(m & Qt.ShiftModifier) || e.key === Qt.Key_Backtab };
        let key = named[e.key] ?? "";
        if (!key && e.key >= Qt.Key_F1 && e.key <= Qt.Key_F24) key = "f" + (e.key - Qt.Key_F1 + 1);
        if (!key && e.key >= Qt.Key_A && e.key <= Qt.Key_Z) key = String.fromCharCode(97 + e.key - Qt.Key_A);
        if (!key && e.key >= Qt.Key_0 && e.key <= Qt.Key_9) key = String(e.key - Qt.Key_0);
        // another character ("-", "?"): as it's typed, Shift already in it
        if (!key && e.text && e.text.length === 1 && e.text > " ") { key = e.text.toLowerCase(); held.Shift = false }
        if (!key) return "";
        return mods.filter(n => held[n]).concat([key]).join("+");
    }

    // yours (followed: also when keys.py sync makes it at the first start; not there yet, the preset holds)
    BarFile { id: userFile; path: root.path; onLoaded: root.read(); onFailed: root.read() }
    BarFile {
        path: Quickshell.shellPath("keys/" + root.preset + ".json")
        onLoaded: root.presetData = Config.parse(text(), root.presetData, "keys/" + root.preset + ".json", this)
    }
    function read() {
        const text = userFile.text();
        if (text.trim()) data = Config.parse(text, data, "keys.json", userFile);
        checker.running = false;
        checker.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/keys.py"), "sync", "--json"];
        checker.running = true;
    }
    // what's wrong in it (keys.py: the same rules as `ostrobar keys check`), shown with the config's problems;
    // sync: the bar's Hyprland binds file written from it too (keys.json "hyprland"; unchanged: not touched)
    Process {
        id: checker
        stdout: StdioCollector {
            onStreamFinished: {
                try { root.problems = JSON.parse(text.trim() || "[]") } catch (e) { console.warn("keys.py check:", e) }
            }
        }
        stderr: StdioCollector { onStreamFinished: if (text.trim()) console.warn("keys.py:", text.trim()) }
    }
    // at the start: made from the preset if it isn't there, the actions an update brings added (and
    // when a pill comes or goes, or Hyprland reloads: below)
    Process {
        id: sync
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/keys.py"), "sync"]
        running: true
        stderr: StdioCollector { onStreamFinished: if (text.trim()) console.warn("keys.py sync:", text.trim()) }
        onExited: userFile.reload()
    }
    Process { id: vimRun; onExited: userFile.reload() }
    // a pill put on the bar or taken off: its part added to your file or taken out (keys.py sync)
    Connections { target: Config; function onDataChanged() { resync.restart() } }
    Timer { id: resync; interval: 1500; onTriggered: { sync.running = false; sync.running = true } }
    // Hyprland reloaded (hyprland.lua changed: a bind of yours there taken out leaves its key to the bar's binds)
    Connections { target: Compositor; function onReloaded() { resync.restart() } }
}
