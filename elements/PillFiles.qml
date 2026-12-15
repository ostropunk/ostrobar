pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import "ConfigText.js" as ConfigText

// PillFiles: a pill's own files, and what its <Name>Config.json says about it: its settings' defaults,
// its card keys, what it gives others. What you set is in Config (Config.settingsOf: yours over these).
//   "lockKey" → pills/lockKey/LockKeyPill.qml, LockKeyConfig.json
// Each file is read once, then watched, and parsed once per change. What comes back is shared: copy it
// (Object.assign({}, …)) before changing it.
Singleton {
    id: root

    function pillName(type) { return type.charAt(0).toUpperCase() + type.slice(1) }
    function pillPath(type) { return Quickshell.shellPath(`pills/${type}/${pillName(type)}Pill.qml`) }
    function configPath(type) { return `pills/${type}/${pillName(type)}Config.json` }

    // a pill written in Python: a pill.py in its folder (and no <Name>Pill.qml), drawn by PythonPill
    readonly property var pyFiles: ({})     // type → a FileView on its pill.py; filled in place
    function isPythonPill(type) {
        let f = pyFiles[type];
        if (!f) {
            f = pyFile.createObject(root, { path: Quickshell.shellPath(`pills/${type}/pill.py`) });
            pyFiles[type] = f;
        }
        return f.text() !== "";
    }
    Component {
        id: pyFile
        FileView { blockLoading: true; printErrors: false }
    }

    // a change of a <Name>Config.json rebuilds the bar, as an edit of config.json does. `revision`
    // counts those changes; it's in every box's spec, since rows equal to the old ones wouldn't
    // rebuild anything.
    property int revision: 0
    readonly property var configFiles: ({})   // type → its FileView; filled in place
    readonly property var parsed: ({})        // type → { text, value }: the text it was parsed from; filled in place
    Component {
        id: pillConfigFile
        BarFile {
            // changed: the boxes are made again with its settings, once it reads whole
            onLoaded: if (changing && (!ConfigText.read(text()).error || !retry())) root.revision++
        }
    }
    function configText(type) {
        let f = configFiles[type];
        if (!f) {
            f = pillConfigFile.createObject(root, { path: Quickshell.shellPath(configPath(type)) });
            configFiles[type] = f;
        }
        return f.text();        // there at once (blockLoading), though `loaded` may not be set yet
    }
    // whether a pill's file was read and there's something in it (it isn't read for the question)
    function hasConfig(type) { return !!configFiles[type]?.text() }
    // what's in it ({}: none, or it can't be read)
    function config(type) {
        const text = configText(type);      // (always asked for: a binding follows the file through it)
        if (!text) return {};
        if (parsed[type]?.text !== text) parsed[type] = { text: text, value: Config.parse(text, {}, configPath(type)) ?? {} };
        return parsed[type].value;
    }
    function objectIn(type, key) {
        const v = config(type)[key];
        return v && typeof v === "object" && !Array.isArray(v) ? v : {};
    }

    // a pill's settings with their defaults
    function settings(type) { return config(type).settings ?? {} }
    // a pill's own card keys, "keys" ({ "mail.reply": ["r"] }): the defaults your keys file (KeyMap)
    // takes the first time
    function keys(type) { return objectIn(type, "keys") }
    // which settings apply only with another's value, "shownWhen": { "model": { "provider": "openmeteo" } }
    // (a value or a list of them)
    function shownWhen(type) { return config(type).shownWhen ?? {} }
    // which settings are places on the screen, set by hand in ⚙ (elements/PlaceOnScreen.qml), "placeable":
    // { "streams": { "width": 380, "height": 64, "onBar": "bell" } }
    function placeable(type) { return config(type).placeable ?? {} }
    // what it gives others through Share, "extras": { "<name>": "what it gives, in a sentence" }; which are
    // on is yours (Config.extraOn)
    function extras(type) { return objectIn(type, "extras") }
    // whether it keeps its text on a side bar (else its glyphs alone, Glyph), "sideText" (false if it
    // doesn't say); the user's own in its entry, { "clock": { "sideText": false } }
    function sideText(type) { return config(type).sideText === true }
    // what it gives the bar, other pills and you without being on the bar, "service" ({ "backends":
    // ["Weather"], "gives": ["…"] }), null if nothing (elements/Services.qml)
    function service(type) { return config(type).service ?? null }

    // what a pill's <Name>Config.json says about each setting: its comment lines right above it and
    // the comment after it on its line ({ "provider": { note, options } }). Lines that list the
    // values one each (// "smhi"   SMHI (Sweden): the Nordics) become `options` ([[value, what]])
    // and stay out of the note
    function settingNotes(type) {
        const text = configText(type);
        const at = ConfigText.topLevelValue(text, "settings");
        if (at.start < 0 || text[at.start] !== "{") return ({});
        const out = {};
        for (const e of ConfigText.entriesAt(text, at.start)) {
            const above = [];
            let ls = text.lastIndexOf("\n", e.start - 1);
            while (ls > 0) {
                const prev = text.lastIndexOf("\n", ls - 1) + 1, line = text.slice(prev, ls).trim();
                if (!line.startsWith("//")) break;
                above.unshift(line.slice(2).trim());
                ls = prev - 1;
            }
            const eol = text.indexOf("\n", e.end), after = text.slice(e.end, eol < 0 ? text.length : eol);
            const m = after.match(/\/\/(.*)$/);
            const lines = [...above, ...(m ? [m[1].trim()] : [])];
            const options = lines.map(l => l.match(/^"([^"]*)"\s{2,}(.*)$/)).filter(x => x).map(x => [x[1], x[2]]);
            const listed = options.length >= 2;
            out[e.key] = { note: lines.filter(l => !listed || !/^"([^"]*)"\s{2,}/.test(l)).join(" "), options: listed ? options : [] };
        }
        return out;
    }
}
