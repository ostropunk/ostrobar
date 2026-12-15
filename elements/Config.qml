pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import "ConfigText.js" as ConfigText

// The config: what's on the bar and how it looks, in two files (docs/reference/config.md):
//   config.default.json   the bar's defaults, shipped with it; never written. Every setting is
//                         explained there.
//   your config.json      only what you change, over the defaults: ~/.config/ostrobar/config.json, or
//                         config.json in the bar's folder if you put one there (and none is in
//                         ~/.config). The ⚙ settings card writes into it; made when it first does.
// A value of yours replaces the default's; an object ("look", "themeApps", "wallpaper", …) is merged
// key by key, but the bar's rows ("bar", "monitors") are always taken whole.
// Edit and save: the bar rebuilds. A broken edit keeps the last good config (and is logged); each
// good one is kept in ~/.local/state/ostrobar/config.last-good.json, which the bar starts with when
// your file is broken at start.
//
// A row comes out as a list of boxes, each  { name, grow, pills: [ { type, yields, props } ] }:
//   "right": [ "weather", { "lockKeys": [ { "lockKey": { "key": "num" } }, "network" ] } ]
//   → [ { name: "weather", pills: [ { type: "weather", props: {} } ] },
//       { name: "lockKeys", pills: [ { type: "lockKey", props: { key: "num" } }, { type: "network", … } ] } ]
//
// A pill named "lockKey" is pills/lockKey/LockKeyPill.qml; its settings' defaults are in
// pills/lockKey/LockKeyConfig.json ("settings", read by PillFiles), and what the config gives it wins.
// The file as text, read and changed with its comments kept, is ConfigText.js.
Singleton {
    id: root

    property var data: ({})         // what the bar uses: the defaults with yours over them
    property var defaults: ({})     // config.default.json
    property var own: ({})          // yours, as last read well
    // where `own` comes from: "yours" (your file), "none" (you have none: the defaults alone),
    // "last good" (your file was broken at start: the last one that worked)
    property string ownFrom: ""

    readonly property string home: Quickshell.env("HOME")
    readonly property string configDir: Paths.config("ostrobar")
    readonly property string stateDir: Paths.state
    // yours: the one in ~/.config, else one in the bar's folder, else (not there yet) ~/.config's
    property FileView userFile: xdgFile
    readonly property string userPath: userFile.path
    property string userText: ""    // its text as last read or written (a write of its own isn't read back)

    // ── the load check: what's wrong with the config now ──
    // Each problem: { text, vars, file, line } (text a key, said by problemText when shown; line 0: none).
    // Shown by the ⚠ box the bar adds at the start of its right row (pills/configCheck) and in one
    // notification whenever the set changes.
    property var fileProblems: []   // from reading the files (apply)
    property var pillReports: []    // pills that couldn't be made (ConfigBox → reportPill): { type, missing, error, line }
    readonly property var valueProblems: {
        const out = [];
        if (Catalog.ready && theme && !Catalog.themes.includes(theme))
            out.push(problem("bar.problem.no_theme", { theme: theme }, userPath, lineOfKey("theme")));
        // something left out of captures, and no plugin: Hyprland paints it black (Captures.qml)
        if (Captures.leavesOut && Captures.plugin !== "" && Captures.plugin !== "loaded")
            out.push(problem("bar.problem.captures_need_plugin", { command: "./install.sh --capture" }, userPath, lineOfKey("captures")));
        if (Catalog.languages.length && language && !Catalog.languages.includes(language))
            out.push(problem("bar.problem.no_language", { language: language }, userPath, lineOfKey("language")));
        return out;
    }
    readonly property var problems: {
        const names = namesIn([data.bar, data.monitors, modeBars, data.services]);
        const own = Pillset.problems.map(p => problem(p.text, p.vars, p.file, 0));       // your own pills
        const keys = KeyMap.problems.map(p => problem(p.text, p.vars, KeyMap.path, p.line ?? 0));   // your keys file (keys.py check)
        const pills = pillReports.filter(r => names.has(r.type)).map(r => {
            const file = r.line ? userPath : defaultFile.path;
            if (!r.missing) return problem("bar.problem.pill_not_made", { pill: r.type, error: r.error }, file, r.line);
            const renamed = Pillset.renamedTo(r.type);
            if (renamed) return problem("bar.problem.pill_renamed", { pill: r.type, name: renamed }, file, r.line);
            return Pillset.known(r.type)
                ? problem("bar.problem.pill_not_downloaded", { pill: r.type }, file, r.line)
                : problem("bar.problem.no_pill", { pill: r.type }, file, r.line);
        });
        // a pill in "services" that has none to keep (no "service" in its <Name>Config.json)
        const at = Math.max(0, ConfigText.topLevelValue(userText, "services").start);
        const idle = services.filter(p => !pillReports.some(r => r.type === p.type) && PillFiles.hasConfig(p.type) && !PillFiles.service(p.type))
            .map(p => problem("bar.problem.pill_no_services", { pill: p.type }, userPath,
                              "services" in own ? ConfigText.lineOf(userText, userText.indexOf(`"${p.type}"`, at)) : 0));
        return fileProblems.concat(valueProblems, own, keys, pills, idle);
    }
    readonly property bool showCheck: problems.length > 0
    property bool stale: false      // your file is broken now: what was read before it still holds
    // what the bar runs on (the ⚠ card, the notification). A function, not a property: as a binding
    // it was the first to touch L, which was then made (and read its files) inside it: a binding loop
    function runningOn() { return stale ? Language.t("bar.the_bar_keeps_your_config_as")
        : ownFrom === "yours" ? Language.t("bar.the_bar_uses_your_config_over")
        : ownFrom === "last good" ? Language.t("bar.the_bar_runs_on_the_last")
        : Language.t("bar.the_bar_runs_on_its_defaults") }
    // a problem: its text's key, the values for it ({ name: "x" }; a value { key: "bar.kind.list" } is
    // a word, said in the language when shown), the file and line (0: none)
    function problem(key, vars, file, line) { return { text: key, vars: vars, file: file, line: line } }
    function problemText(p) {
        const vars = {};
        for (const k of Object.keys(p.vars ?? {})) vars[k] = p.vars[k]?.key ? Language.t(p.vars[k].key) : p.vars[k];
        return Language.t(p.text, vars);
    }
    function lineOfKey(key) { return key in own ? ConfigText.lineOf(userText, ConfigText.topLevelValue(userText, key).start) : 0 }
    // a pill that couldn't be made (no folder, or its QML has an error)
    // (kept apart and added a moment later: a pill is made while the bar works out its boxes, which
    // read the problems: written there and then, that would be a binding loop)
    property var pendingReports: []
    function reportPill(type, error) {
        if (pillReports.concat(pendingReports).some(r => r.type === type)) return;
        const at = userText.indexOf(`"${type}"`);
        pendingReports.push({ type: type, missing: /No such file|does not exist|not found/i.test(error),
                              error: error.split("\n")[0].replace(/^.*?:\d+:\d+: /, ""), line: at >= 0 ? ConfigText.lineOf(userText, at) : 0 });
        Qt.callLater(flushReports);
    }
    function flushReports() {
        if (!pendingReports.length) return;
        pillReports = pillReports.concat(pendingReports);
        pendingReports = [];
    }
    // every pill named in some rows (a box's name, a list of pills, isn't one)
    function namesIn(node, out) {
        out = out ?? new Set();
        if (typeof node === "string") out.add(node);
        else if (Array.isArray(node)) node.forEach(n => namesIn(n, out));
        else if (node && typeof node === "object")
            for (const k of Object.keys(node)) {
                const v = node[k];
                if (Array.isArray(v)) namesIn(v, out);
                else if (v && typeof v === "object" && !["left", "center", "right", "middle", "side", ...edges].includes(k) && !(k in (data.monitors ?? {}))) out.add(k);
                else if (v && typeof v === "object") namesIn(v, out);
            }
        return out;
    }

    // your config in an editor: $VISUAL / $EDITOR (else nvim, vim, nano) in a terminal
    // (scripts/terminal.sh: $TERMINAL, else one installed); without either, whatever opens it (xdg-open). Made first if
    // you have none yet.
    function openConfig() {
        if (!userText.trim()) { userFile.setText(newFile); apply(newFile) }
        Quickshell.execDetached(["sh", "-c", `
            f="$1"
            ed="\${VISUAL:-$EDITOR}"
            for e in nvim vim nano; do [ -n "$ed" ] || ! command -v $e >/dev/null || ed=$e; done
            if [ -n "$ed" ]; then "$2" -- $ed "$f"; [ $? = 127 ] || exit 0; fi
            exec xdg-open "$f"`, "sh", userPath, Quickshell.shellPath("elements/scripts/terminal.sh")]);
    }

    // ── reset and restore (the ⚠ card, the ⚙ card, ipc): your file is backed up first ──
    // restore: your file back to the last version that worked (there's one, and it isn't what's
    // there now); reset: your file emptied, so the bar runs on its defaults
    readonly property bool canRestore: lastGoodText.trim() !== "" && lastGoodText !== userText && !!ConfigText.read(lastGoodText).value
    property string lastGoodText: ""
    property bool emptySeen: false          // (apply: your file read empty once, checked again)
    function backup() {
        if (!userText.trim()) return "";
        const path = `${stateDir}/config-${Qt.formatDateTime(new Date(), "yyyyMMdd-HHmmss")}.json`;
        backupFile.path = path;
        backupFile.setText(userText);
        // the newest ten kept (configtext.py's KEEP_BACKUPS), older ones deleted: they hold your places
        Quickshell.execDetached(["sh", "-c", 'ls -1 "$1"/config-[0-9]*-[0-9]*.json 2>/dev/null | sort -r | tail -n +11 | while read -r f; do rm -f "$f"; done', "trim", stateDir]);
        return path;
    }
    FileView { id: backupFile; printErrors: false; atomicWrites: false }
    function restore(): string {
        if (!canRestore) return "nothing to restore";
        const saved = backup(), text = lastGoodText;
        userFile.setText(text);
        apply(text);
        return saved ? `restored; the broken one is in ${saved}` : "restored";
    }
    function reset(): string {
        const saved = backup();
        userFile.setText(newFile);
        apply(newFile);
        return saved ? `reset to the defaults; your old config is in ${saved}` : "reset to the defaults";
    }

    // ipc: `qs ipc -p ~/.config/quickshell/ostrobar call config problems | open | restore | reset`
    IpcHandler {
        target: "config"
        function problems(): string {
            return root.problems.map(p => root.problemText(p) + (p.line ? ` (${p.file}:${p.line})` : ` (${p.file})`)).join("\n") || "none";
        }
        function open(): void { root.openConfig() }
        function restore(): string { return root.restore() }
        function reset(): string { return root.reset() }
    }

    // one notification when the problems change (not for every save that keeps them as they are)
    property string notified: ""
    onProblemsChanged: notifySoon.restart()
    Timer {
        id: notifySoon
        interval: 1500      // a start or a save reads the files a few times: once they've settled
        onTriggered: {
            // the line, unless the text already says it (a file that can't be read)
            const show = p => root.problemText(p) + (p.line && !p.lineInText ? " · " + Language.t("bar.line", { line: p.line }) : "");
            const key = JSON.stringify(root.problems.map(show));
            if (!root.problems.length) { root.notified = ""; return }
            if (key === root.notified) return;
            root.notified = key;
            const lines = root.problems.slice(0, 3).map(show);
            if (root.problems.length > 3) lines.push(Language.t("bar.and_more", { count: root.problems.length - 3 }));
            if (root.ownFrom !== "yours" || root.stale) lines.push(root.runningOn());
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "dialog-warning",
                                     Language.t("bar.ostrobar_the_config_has_a_problem"), lines.join("\n")]);
        }
    }

    BarFile {
        id: defaultFile
        path: Quickshell.shellPath("config.default.json")
        onLoaded: root.refresh()
        onFailed: err => console.warn(`config.default.json: can't read it (${err})`)
    }
    FileView {
        id: xdgFile
        path: root.configDir + "/config.json"
        blockLoading: true
        watchChanges: true      // also when it's made later (by you, or the ⚙ card)
        printErrors: false      // not there is fine: the defaults alone
        atomicWrites: false     // write in place, so editors, watchers and a stow link keep the file
        onFileChanged: { reload(); settle.restart() }
        onLoaded: root.refresh()
    }
    FileView {
        id: folderFile
        path: Quickshell.shellPath("config.json")
        blockLoading: true
        watchChanges: true
        printErrors: false
        atomicWrites: false
        onFileChanged: { reload(); settle.restart() }
        onLoaded: root.refresh()
        onLoadFailed: root.refresh()
    }
    // once more after a change has settled: a program writing in place empties the file first
    // (Python's open(…, "w")), and a change that comes while the last one is still being read can
    // be dropped, leaving that empty moment as what was read: the defaults, English
    Timer {
        id: settle
        interval: 400
        onTriggered: { xdgFile.reload(); folderFile.reload() }
    }
    FileView {
        id: lastGood
        path: root.stateDir + "/config.last-good.json"
        blockLoading: true
        printErrors: false
    }
    Component.onCompleted: refresh()

    // read both files again: the defaults, and yours over them
    function refresh() {
        userFile = xdgFile.text().trim() || !folderFile.text().trim() ? xdgFile : folderFile;
        apply(userFile.text());
    }
    function apply(src) {
        userText = src;
        if (!lastGoodText) lastGoodText = lastGood.text();
        const found = [];
        let broken = false;
        const d = ConfigText.read(defaultFile.text() || "{}");
        if (d.error && defaultFile.retry()) return;     // caught halfway through a change: again in a moment
        if (d.error) found.push(problem("bar.problem.defaults_damaged", { line: d.error.line }, defaultFile.path, d.error.line));
        else defaults = d.value;
        const both = xdgFile.text().trim() && folderFile.text().trim();
        if (both) found.push(problem("bar.problem.two_configs", { used: xdgFile.path, ignored: folderFile.path }, folderFile.path, 0));
        if (!src.trim() && ownFrom === "yours" && !emptySeen) {
            // yours just went empty: believed only if it still is once the writing has settled
            emptySeen = true; settle.restart(); return;
        }
        emptySeen = false;
        if (!src.trim()) {
            own = {}; ownFrom = "none";
        } else {
            const p = ConfigText.read(src);
            if (!p.error && p.value && typeof p.value === "object" && !Array.isArray(p.value)) {
                own = checked(p.value, src, found); ownFrom = "yours";
                if (lastGood.text() !== src) lastGood.setText(src);
                lastGoodText = src;
            } else {
                if (ownFrom === "" || ownFrom === "none") {
                    // broken at start: the last one that worked, else the defaults alone
                    const lg = lastGood.text().trim() ? ConfigText.read(lastGood.text()) : { error: true };
                    own = lg.error ? {} : lg.value;
                    ownFrom = lg.error ? "none" : "last good";
                }   // broken while running: what was read last stays
                const line = p.error ? p.error.line : 1;
                const why = p.error?.comma ? Language.t("bar.a_comma_missing_at_the_end", { line: line }) : Language.t("bar.line", { line: line });
                found.push(Object.assign(problem("bar.problem.config_unreadable", { why: why }, userPath, line), { lineInText: true }));
                broken = true;
            }
        }
        fileProblems = found;
        stale = broken && ownFrom === "yours";
        data = merge(defaults, own);
        // a config from before the extras were opt-in (no "extras"): the extras of its pills are written
        // in, turned on, once, so nothing it had goes away with the update
        if (ownFrom === "yours" && !broken && !("extras" in own)) Qt.callLater(migrateExtras);
    }
    // your settings, checked against the defaults: a setting the bar doesn't know is pointed out
    // (it's left in: harmless); one of the wrong kind is pointed out and left out (the default is used)
    readonly property var extraKinds: ({ automations: "list", automationsOn: "boolean", monitors: "object", home: "object" })
    readonly property var keyringKeys: ["location", "home"]    // (elements/scripts/privateplace.py)
    function kindOf(v) {
        return Array.isArray(v) ? "list" : v === null ? "null" : typeof v === "object" ? "object"     // bar.kind.<it>
             : typeof v === "boolean" ? "boolean" : typeof v === "number" ? "number" : "text";
    }
    function checked(value, src, found) {
        const out = {};
        for (const k of Object.keys(value)) {
            const want = k in defaults ? kindOf(defaults[k]) : extraKinds[k];
            const line = ConfigText.lineOf(src, ConfigText.topLevelValue(src, k).start);
            if (!want) { found.push(problem("bar.problem.unknown_setting", { setting: k }, userPath, line)); out[k] = value[k]; continue }
            // (your places may say "keyring": kept there; "location" may say "home": elements/Location.qml)
            if (kindOf(value[k]) !== want && !(value[k] === "keyring" && keyringKeys.includes(k)) && !(k === "location" && value[k] === "home")) { found.push(problem("bar.problem.wrong_kind", { setting: k, want: { key: "bar.kind." + want }, got: { key: "bar.kind." + kindOf(value[k]) } }, userPath, line)); continue }
            out[k] = value[k];
        }
        const bar = out.bar;
        if (bar) for (const row of ["left", "center", "right"])
            if (row in bar && !Array.isArray(bar[row])) found.push(problem("bar.problem.row_not_a_list", { row: row }, userPath, ConfigText.lineOf(src, src.indexOf(`"${row}"`))));
        return out;
    }
    function merge(base, over) {
        const out = Object.assign({}, base);
        for (const k of Object.keys(over)) {
            const d = out[k], v = over[k];
            const plain = x => x && typeof x === "object" && !Array.isArray(x);
            out[k] = plain(d) && plain(v) && k !== "bar" && k !== "monitors" ? Object.assign({}, d, v) : v;
        }
        return out;
    }

    readonly property string theme: data.theme ?? ""
    readonly property string language: data.language ?? ""
    // Super+B: the hover card opens on the focused pill while moving (else a ring shows it)
    readonly property bool keyboardPeek: data.keyboardPeek === true
    // what changed files do to the running bar: "restart" (it starts again: always clean) or "hot" (it
    // reloads in place: quicker, for working on pills).
    // OSTROBAR_RELOAD=hot in the bar's environment wins (the hot-reload test).
    readonly property string reload: (Quickshell.env("OSTROBAR_RELOAD") || data.reload) === "hot" ? "hot" : "restart"
    // a developer's: restart when the bar folder's git commit changes (a merge Quickshell's watcher missed);
    // read every 5 s, so off unless asked for (OSTROBAR_WATCH_COMMITS=1 in the environment too: the test)
    readonly property bool watchCommits: Quickshell.env("OSTROBAR_WATCH_COMMITS") === "1" || data.watchCommits === true
    // a developer's: log the bar's starts and restarts, and why (elements/scripts/barlog.sh; read with
    // devtools/restarts.sh). OSTROBAR_LOG_RESTARTS=1 in the environment too (the test)
    readonly property bool logRestarts: Quickshell.env("OSTROBAR_LOG_RESTARTS") === "1" || data.logRestarts === true
    // look for an update of the bar itself twice a day (elements/BarUpdates.qml); on unless false.
    // OSTROBAR_CHECK_UPDATES=0 / 1 in the environment wins (the tests)
    readonly property bool checkUpdates: { const e = Quickshell.env("OSTROBAR_CHECK_UPDATES");
                                           return e === "1" || (e !== "0" && data.checkUpdates !== false) }
    readonly property bool keyboardVim: data.keyboardVim === true
    // Super+B starts on: "last" (where you left off), "left", "center", "right", or a pill's name
    readonly property string keyboardStart: typeof data.keyboardStart === "string" && data.keyboardStart ? data.keyboardStart : "last"
    readonly property bool hoverPeek: data.hoverPeek !== false
    // where the rows given straight go ("bar": { "left": … }): "top" or "bottom" (the ⚙ card's switch).
    // An edge's own rows ("bar": { "bottom": { … } }) are on that edge whatever this says
    readonly property string barEdge: ["bottom", "left", "right"].includes(data.barEdge) ? data.barEdge : "top"
    // what screen captures leave out (Captures.qml): the bar, the notifications
    readonly property bool captureBar: data.captures?.noBar !== true
    readonly property bool captureNotifications: data.captures?.noNotifications !== true
    // the count-in before a screen recording: whole seconds, 0 (none) … 60
    readonly property int captureCountIn: { const n = data.captures?.countIn; return typeof n === "number" ? Math.max(0, Math.min(60, Math.round(n))) : 0 }
    // exact sizes over the theme's ({ "animation": 200, "cardRadius": 16, … }; Theme.size)
    readonly property var look: data.look && typeof data.look === "object" && !Array.isArray(data.look) ? data.look : ({})
    // which apps follow the bar's theme (theming/apply.py): { "kitty": true, "nvim": false, … }; an
    // app it doesn't name follows
    readonly property var themeApps: data.themeApps && typeof data.themeApps === "object" ? data.themeApps : ({})
    // fonts over the theme's: { "bar": "", "desktop": "", "monospace": "" } ("" = the theme's; Theme.qml)
    readonly property var fonts: data.fonts && typeof data.fonts === "object" && !Array.isArray(data.fonts) ? data.fonts : ({})
    // things by themselves (Automations.qml): the automations, and whether they're followed (the ⚙
    // card's switch)
    readonly property var automations: Array.isArray(data.automations) ? data.automations : []
    readonly property bool automationsOn: data.automationsOn !== false
    // when the night light pauses (Automations.qml): { "apps": [window classes], "fullscreen": true }
    // the wallpaper per theme (theming/apply.py): { "pictures": {…} }
    readonly property var wallpaper: data.wallpaper && typeof data.wallpaper === "object" ? data.wallpaper : ({})
    readonly property var nightLightExceptions: data.nightLightExceptions && typeof data.nightLightExceptions === "object" ? data.nightLightExceptions : ({})

    // a new config of yours, the first time something is written into it
    readonly property string newFile: "// Your ostrobar settings: only what you change; everything else comes from the bar's defaults\n"
        + "// (config.default.json in the bar's folder, where every setting is explained). Edit and save: the\n"
        + "// bar follows straight away. docs/reference/config.md.\n{\n}\n"

    // change one top-level value in your config ("theme", "language"), as text: the comments, the
    // layout and everything else stay as written. Not there yet → added at the top (and the file
    // made, if you had none). The file changes → the bar follows like after any edit. (The settings
    // card uses it.) The defaults are never written.
    // null (or undefined) takes the key out. A list of objects ("automations") gets one per line.
    function setValue(key, value) {
        const src = userText.trim() ? userText : newFile;
        if (ConfigText.topLevelValue(src, key).open < 0) { console.warn(`${userPath}: can't change it, no { … } found`); return }
        const out = ConfigText.withValue(src, key, value);
        if (out === src) return;
        userFile.setText(out);
        apply(out);     // a write of its own doesn't come back as a change
    }
    // change some entries of a top-level object in your config ("look": { "radius": 8 }), each on
    // its own: only those entries change, the rest of the object and the file stay as written. A
    // value null takes the entry out, and the object too once it's empty (your file holds only what
    // you changed). The same as elements/scripts/configtext.py set_member.
    function setMembers(key, changes) {
        let out = userText.trim() ? userText : newFile;
        if (ConfigText.topLevelValue(out, key).open < 0) { console.warn(`${userPath}: can't change it, no { … } found`); return }
        out = ConfigText.withMembers(out, key, changes);
        if (out === userText) return;
        userFile.setText(out);
        apply(out);
    }
    // change a pill's settings in your config, wherever it's on the bar ("bar" and "monitors"), as
    // text: "departures" becomes { "departures": { "stop": … } }, settings it has are merged with
    // these; a value null takes that setting out (and a pill left with none is its name again). Your
    // config without rows of its own gets the defaults' rows first (comments and all). The same as
    // elements/scripts/configtext.py set_pill. false when the pill isn't on the bar.
    function setPill(type, settings) {
        const out = ConfigText.withPill(userText.trim() ? userText : newFile, defaultFile.text(), type, settings);
        if (out === null) return false;
        if (out !== userText) { userFile.setText(out); apply(out) }
        return true;
    }

    // whether a monitor gets a bar ("monitors": { "HDMI-A-2": false } leaves it without one)
    function wantsBar(screen) { return data.monitors?.[screen] !== false && Modes.bar !== false }
    // the bars of config.json's "modes" (Modes.qml): their rows, for the checks on what's named
    readonly property var modeBars: { const m = data.modes; return m && typeof m === "object" ? Object.values(m).map(x => x?.bar).filter(b => b && typeof b === "object") : [] }

    // the screen's layout: a mode's rows while one is on (Modes.qml: for every monitor), else its own
    // rows under "monitors", else "bar" (a monitor's entry with only "barEdge" keeps the bar's rows,
    // on its own edge)
    function layoutOf(screen) {
        if (Modes.bar && typeof Modes.bar === "object") return Modes.bar;
        const own = data.monitors?.[screen];
        return own && typeof own === "object" && ["left", "center", "right", "side", ...edges].some(k => k in own) ? own : (data.bar ?? {});
    }
    // where a screen's rows given straight go: its own "barEdge" under "monitors", else the bar's
    function edgeOf(screen) {
        const e = data.monitors?.[screen]?.barEdge;
        return ["top", "bottom", "left", "right"].includes(e) ? e : barEdge;
    }
    // the edges a screen has a bar on: an edge's own rows ("bottom": { "left": … }), and barEdge for
    // rows given straight (the form without an edge: { "left": …, "center": …, "right": … }), unless
    // that edge has rows of its own
    // (and the side bars: "side": { "left": { "width": "compact", "top": …, "middle": …, "bottom": … } })
    readonly property var edges: ["top", "bottom"]
    readonly property var sides: ["left", "right"]
    function sideOf(l, side) { const s = l.side?.[side]; return s && typeof s === "object" && !Array.isArray(s) ? s : null }
    function edgesFor(screen) {
        const l = layoutOf(screen);
        const out = edges.filter(e => l[e] && typeof l[e] === "object" && !Array.isArray(l[e]));
        const sideBars = sides.filter(e => sideOf(l, e));
        const e = edgeOf(screen);
        // (rows given straight go to barEdge: a side too, unless that side has rows of its own)
        if (["left", "center", "right"].some(r => Array.isArray(l[r])) && !out.includes(e) && !sideBars.includes(e)) {
            if (sides.includes(e)) sideBars.push(e); else out.unshift(e);
        }
        return (out.length || !sideBars.length ? (out.length ? out : [e]) : []).concat(sideBars);
    }
    // a side bar's width: "compact" (a glyph, or two characters, a row) or "wide" (four)
    // (rows given straight on a side, "barEdge": "left": config.json's "barWidth")
    function sideWidth(screen, side) { return (sideOf(layoutOf(screen), side)?.width ?? data.barWidth) === "wide" ? "wide" : "compact" }
    function layoutFor(screen, edge) {
        const all = layoutOf(screen);
        const side = sides.includes(edge) ? sideOf(all, edge) : null;
        const own = side ? { left: side.top, center: side.middle, right: side.bottom } : all[edge ?? edgeOf(screen)];
        const l = own && typeof own === "object" && !Array.isArray(own) ? own : all;
        const rev = PillFiles.revision;
        const row = r => boxes(r).map(b => Object.assign(b, { revision: rev }));
        const right = row(l.right);
        // the load check's ⚠ box, first in the right row while something's wrong (unless placed by hand)
        if (showCheck && !namesIn(l).has("configCheck"))
            right.unshift({ name: "configCheck", pills: [pill("configCheck")], revision: rev });
        return { left: row(l.left), center: row(l.center), right: right };
    }

    // a row: "name" is a pill in a box of its own, { "name": [ pills… ] } a named box,
    // { "name": { settings… } } a pill with settings (in a box of its own)
    function boxes(row) {
        return (Array.isArray(row) ? row : []).map(e => {
            if (typeof e === "string") return { name: e, pills: [pill(e)] };
            const key = Object.keys(e).find(k => Array.isArray(e[k]));
            // "anchor": true on the box, or on one of its pills (then that pill is what's centred)
            if (key !== undefined) {
                const pills = e[key].map(pill);
                return { name: key, grow: e.grow, anchor: e.anchor === true || pills.some(p => p.anchor), pills: pills };
            }
            const name = Object.keys(e)[0] ?? "", one = pill(e);
            return { name: name, grow: e[name]?.grow, anchor: one.anchor, pills: [one] };
        });
    }
    function pill(p) {
        if (typeof p === "string") return { type: p, yields: false, anchor: false, props: {} };
        const type = Object.keys(p)[0] ?? "";
        const props = Object.assign({}, p[type]);
        const yields = !!props.yields, anchor = props.anchor === true;
        delete props.yields; delete props.grow; delete props.anchor;
        return { type: type, yields: yields, anchor: anchor, props: props };
    }

    // ── extras (what a pill gives others through Share): opt-in, config.json "extras": { "weather.now": true }.
    // A pill's own are in its <Name>Config.json "extras": { "<name>": "what it gives, in a sentence" } ──
    function extraOn(id) { return data.extras?.[id] === true }
    function setExtra(id, on) {
        const next = Object.assign({}, own.extras ?? {});
        next[id] = !!on;
        setValue("extras", next);
    }
    function migrateExtras() {
        if (ownFrom !== "yours" || "extras" in own) return;
        const next = {};
        for (const p of pillsOnBar().concat(services))
            for (const id of Object.keys(PillFiles.extras(p.type))) next[id] = true;
        console.log(`config: the extras are opt-in now; on for your pills: ${Object.keys(next).join(", ") || "none"}`);
        setValue("extras", next);
    }
    // the pills whose services run without them on the bar (config.json "services", elements/Services.qml):
    // [{ type, props }], each written like in a row: "weather" or { "weather": { "provider": "metno" } }
    readonly property var services: { const l = data.services; return Array.isArray(l) ? l.map(pill).filter(p => p.type) : [] }
    function isService(type) { return services.some(p => p.type === type) }
    function onBar(type) { return pillsOnBar().some(p => p.type === type) }
    // a pill's entry: where it's first on the bar, else in "services"; null: in neither
    // (the bar's, a monitor's, then "services", then a mode's bar: a mode's rows name it bare, and its
    // settings stayed the defaults while it was only a background service)
    function pillEntry(type) {
        const own = pillsOnBar(false).find(p => p.type === type);
        return own ?? services.find(p => p.type === type) ?? pillsOnBar().find(p => p.type === type) ?? null;
    }
    // a pill's settings as its backend sees them: the defaults (<Name>Config.json) with yours over them,
    // from its entry. A backend reads them itself, so they hold without the pill on the bar too:
    //     readonly property var settings: Config.settingsOf("weather")
    function settingsOf(type) { PillFiles.revision; return Object.assign({}, PillFiles.settings(type), pillEntry(type)?.props ?? {}) }
    // keep a pill's services without it on the bar, or stop (on: false): its entry in "services" added
    // or taken out; added with the settings it has on the bar
    function setService(type, on) {
        if (on === isService(type)) return;
        const list = Array.isArray(data.services) ? data.services : [];
        const keep = list.filter(e => (typeof e === "string" ? e : Object.keys(e ?? {})[0]) !== type);
        const props = pillsOnBar().find(p => p.type === type)?.props ?? {};
        const next = on ? keep.concat([Object.keys(props).length ? { [type]: props } : type]) : keep;
        setValue("services", next.length || Array.isArray(defaults.services) && defaults.services.length ? next : null);
        // kept for its services: its extras are what it does then, so they're turned on with it
        if (on) {
            const ex = Object.assign({}, own.extras ?? {});
            for (const id of Object.keys(PillFiles.extras(type))) ex[id] = true;
            setValue("extras", ex);
        }
    }
    // every pill on the bar (all monitors, both edges, and the modes' bars unless withModes is false),
    // once each: [{ type, props }] (its settings where it's first)
    function pillsOnBar(withModes) {
        const seen = {}, out = [];
        const layouts = [data.bar ?? {}, ...Object.values(data.monitors ?? {}).filter(m => m && typeof m === "object"), ...(withModes === false ? [] : modeBars)];
        for (const l of layouts)
            for (const part of [l, ...edges.map(e => l[e]).filter(x => x && typeof x === "object")])
                for (const r of ["left", "center", "right"])
                    for (const b of boxes(part[r]))
                        for (const p of b.pills)
                            if (p.type && !seen[p.type]) { seen[p.type] = true; out.push(p) }
        return out;
    }

    // JSON with // comments (outside strings) and trailing commas; on an error, `previous` is kept
    // (and it's logged with its line). `file` (a BarFile): caught halfway through a change, it's read
    // again in a moment, quietly
    function parse(src, previous, what, file) {
        const r = ConfigText.read(src);
        if (r.error && file?.retry?.()) return previous;
        if (r.error) { console.warn(`${what}: can't be read at line ${r.error.line}`); return previous }
        return r.value;
    }
}
