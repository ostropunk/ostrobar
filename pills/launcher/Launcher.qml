pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import qs.elements

// Backend for the launcher pill (LauncherPill.qml): apps, a calculator (qalc), websites
// in your browser, and emoji / symbols / kaomoji to copy (rofimoji's data, scripts/symbols.py).
//   qs -p ~/.config/quickshell/ostrobar ipc call launcher toggle          open/close (Super+Space)
//   qs -p ~/.config/quickshell/ostrobar ipc call launcher mode emoji      open on a tab: apps · emoji · symbols · kaomoji · clipboard
//   qs -p ~/.config/quickshell/ostrobar ipc call launcher search "2^10"   open with something typed in
Singleton {
    id: root

    signal toggleRequested(string mode)
    signal searchRequested(string text)

    // ── what's used most (survives restarts) ──
    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    StateFile {
        id: file
        name: "launcher.json"
        JsonAdapter {
            id: cfg
            property var launches: ({})     // desktop entry id → times started
            property var recent: []         // copied characters, newest first
        }
    }
    function launchCount(id) { return cfg.launches[id] ?? 0 }
    readonly property var recent: cfg.recent

    // ── apps ──
    readonly property var apps: DesktopEntries.applications.values
        .filter(e => !e.noDisplay)
        .sort((a, b) => a.name.localeCompare(b.name))
    function launch(e) {
        const l = Object.assign({}, cfg.launches);
        l[e.id] = (l[e.id] ?? 0) + 1;
        cfg.launches = l;
        if (e.runInTerminal) Quickshell.execDetached([Quickshell.shellPath("elements/scripts/terminal.sh"), "--"].concat(e.command));
        else e.execute();
    }

    // ── websites → a new tab in your browser ──
    function urlFor(q) {
        q = q.trim();
        if (/\s/.test(q) || q === "") return "";
        if (/^(https?|file):\/\/\S+$/i.test(q)) return q;
        if (/^localhost(:\d+)?(\/\S*)?$/i.test(q)) return "http://" + q;
        if (/^www\.\S+\.\S+$/i.test(q)) return "https://" + q;
        // name.tld, sub.name.tld/path… — the last label must be letters, so "1.5" isn't a site
        if (/^([a-z0-9-]+\.)+[a-z]{2,}(:\d+)?([/?#]\S*)?$/i.test(q)) return "https://" + q;
        return "";
    }
    // browser: the pill's setting, a command ("zen-browser"); "" = the system's default (xdg-open)
    function openUrl(url, browser) {
        Quickshell.execDetached(browser ? [browser, url] : ["xdg-open", url]);
        focusBrowser.name = browser || defaultBrowser;
        focusBrowser.restart();
    }
    // anything else: search: the pill's setting, an address with %s for the words; "" = the
    // browser's own engine (`--search`: Firefox, Zen, LibreWolf …; needs a browser set)
    function searchWeb(q, browser, search) {
        q = q.trim();
        if (!search && browser) {
            Quickshell.execDetached([browser, "--search", q]);
            focusBrowser.name = browser;
            focusBrowser.restart();
        } else {
            openUrl((search || "https://duckduckgo.com/?q=%s").replace("%s", encodeURIComponent(q)), browser);
        }
    }
    // the default browser's desktop entry ("zen.desktop"), for finding its window
    property string defaultBrowser: ""
    Process {
        running: true
        command: ["xdg-settings", "get", "default-web-browser"]
        stdout: StdioCollector { onStreamFinished: root.defaultBrowser = text.trim().replace(/\.desktop$/, "") }
    }
    // a browser opens the tab in the window it has, without taking the focus: bring that window
    // forward. Its window class is in the name ("zen" in "zen-browser", "firefox", "brave-browser")
    Timer {
        id: focusBrowser
        property string name: ""
        interval: 500
        onTriggered: {
            const n = name.split("/").pop().toLowerCase();
            const w = n && Hyprland.toplevels.values.find(t => {
                const c = (t.wayland?.appId ?? t.lastIpcObject?.class ?? "").toLowerCase();
                return c && (n.includes(c) || c.includes(n));
            });
            if (w) Hyprland.dispatch(`hl.dsp.focus({ window = "address:0x${w.address.replace(/^0x/, "")}" })`);
        }
    }

    // ── calculator (qalc; the answer follows the system language, e.g. 0,5) ──
    // only things that look like maths go to qalc, otherwise "firefox" would be 0
    function looksLikeMath(q) {
        q = q.trim();
        if (q.startsWith("=")) return q.length > 1;
        if (!/\d/.test(q) && !/\b(pi|e|tau)\b/i.test(q)) return false;
        return /[-+*\/^%×÷!()]|\b(to|in|sqrt|sin|cos|tan|log|ln|exp|mod|rem)\b|\d\s*[a-zA-Z€$£°]/.test(q);
    }
    property string calcFor: ""        // expression the answer below belongs to
    property string calcResult: ""
    property string wantCalc: ""
    function calc(q) {
        q = q.trim().replace(/^=\s*/, "");
        wantCalc = q;
        if (q === "") { calcFor = ""; calcResult = ""; return }
        if (!calcProc.running) calcProc.start(q);
    }
    Process {
        id: calcProc
        property string expr: ""
        function start(q) { expr = q; command = ["qalc", "-t", "--", q]; running = true }
        stdout: StdioCollector {
            onStreamFinished: {
                const r = text.trim().split("\n").pop() ?? "";
                // qalc echoes plain words back or fails on nonsense — no answer then
                root.calcResult = r !== "" && r !== calcProc.expr && !/^error/i.test(r) ? r : "";
                root.calcFor = calcProc.expr;
            }
        }
        onExited: if (root.wantCalc !== expr && root.wantCalc !== "") Qt.callLater(() => start(root.wantCalc))
    }

    // ── emoji / symbols / kaomoji ──
    // ~18 000 of them, searched by a helper process (scripts/symbols.py serve), not in the bar: in
    // the bar's JavaScript they took ~40 MB that it kept even after letting go of them. The helper
    // starts when a symbol tab is picked, answers each search with just the rows to show, and stops
    // two minutes after the launcher closes, which hands all its memory back.
    property bool symbolsLoaded: false      // the helper has answered (until then: "Loading…")
    property var symResults: []             // the last search's rows: [{ c, n, g }]
    property int symSeq: 0                  // each search's number: only the latest answer counts
    property string symPending: ""          // a search sent before the helper was up
    function loadSymbols() {
        dropTimer.stop();
        if (!symProc.running) symProc.running = true;
    }
    function release() { if (symProc.running) dropTimer.restart() }
    function searchSymbols(tab, q, limit) {
        loadSymbols();
        const req = JSON.stringify({ id: ++symSeq, tab, q, limit, recent }) + "\n";
        if (symProc.ready) symProc.write(req); else symPending = req;
    }
    Process {
        id: symProc
        property bool ready: false     // up (it was asked before: symPending)
        command: ["python3", "-I", Quickshell.shellPath("pills/launcher/scripts/symbols.py"), "serve", "--lang", Language.lang]
        stdinEnabled: true
        onStarted: { ready = true; if (root.symPending) { write(root.symPending); root.symPending = "" } }
        onRunningChanged: if (!running) { ready = false; root.symbolsLoaded = false; root.symResults = [] }
        stdout: SplitParser {
            onRead: line => {
                let j;
                try { j = JSON.parse(line) } catch (e) { return }
                if (j.id !== root.symSeq) return;
                root.symResults = j.rows.map(r => ({ c: r[0], n: r[1], g: r[2] }));
                root.symbolsLoaded = true;
            }
        }
        stderr: SplitParser { onRead: line => console.warn("launcher:", line) }
    }
    Timer { id: dropTimer; interval: 120000; onTriggered: symProc.running = false }

    // ── clipboard history (cliphist; Hyprland starts `wl-paste --watch cliphist store` for text and
    // images). Read when the tab opens, never kept: [{ id, text, image }] newest first. Images are
    // decoded into the cache for thumbnails (the newest ones only, once). What a password manager
    // marks as secret (KeePassXC) never gets there: wl-paste passes the mark on, cliphist skips it.
    property var clips: []
    property bool clipsLoaded: false
    // copied from elsewhere, an entry can still be a password (another manager, a website, a file): one
    // that looks like one is shown hidden, and screen readers only hear that it's hidden (a click still
    // copies it). Looks like one: a known key/token shape, or a single word of 10–128 characters with
    // digits and at least three kinds of character (lower, upper, digit, sign) that change at least every
    // other character, as a generated one does ("aX9!kd83Lm2q", not "MyVariable2" or "Señortime!"). Not addresses, paths, e-mails
    function looksSecret(t) {
        const s = String(t ?? "").trim();
        if (s.length < 8 || s.length > 4096) return false;
        if (/-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(s)) return true;
        if (/\s/.test(s) || s.length > 128) return false;
        if (/^(ghp_|gho_|github_pat_|glpat-|sk-|xox[abpr]-|AKIA[0-9A-Z]{12}|eyJ[\w-]+\.[\w-]+\.)/.test(s)) return true;
        if (/:\/\/|^[~\/.]|^[^@\s]+@[^@\s]+\.\w+$|^www\./i.test(s)) return false;
        // (letters of any language by their case: Qt's JavaScript has no \p{…} classes)
        const kind = c => c !== c.toUpperCase() ? 0 : c !== c.toLowerCase() ? 1 : /[0-9]/.test(c) ? 2 : 3;
        const ks = [...s].map(kind);
        const changes = ks.filter((k, i) => i > 0 && k !== ks[i - 1]).length;
        if (/^[0-9a-f-]+$/i.test(s)) return false;          // hex: an id or a hash (a UUID, a commit)
        if (/^v?\d+(\.\d+)+/i.test(s)) return false;        // a version (v0.1.0-rc2)
        return s.length >= 10 && ks.includes(2) && new Set(ks).size >= 3 && changes / ks.length >= 0.5;
    }
    // the pictures' thumbnails in RAM (the runtime folder: emptied at logout), like the history itself
    // (~/.config/cliphist/config: db-path in /run/user/<uid>, docs/how-to/clipboard-history.md)
    readonly property string clipCache: (Quickshell.env("XDG_RUNTIME_DIR") ? Quickshell.env("XDG_RUNTIME_DIR") + "/ostrobar"
                                         : (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar") + "/clips"
    function loadClips() { if (!clipList.running) clipList.running = true }
    function dropClips() { clips = []; clipsLoaded = false; thumbsReady = ({}) }
    Process {
        id: clipList
        command: ["cliphist", "list"]
        stdout: StdioCollector {
            onStreamFinished: {
                const out = [];
                for (const line of text.split("\n")) {
                    const tab = line.indexOf("\t");
                    if (tab < 0) continue;
                    const id = line.slice(0, tab), body = line.slice(tab + 1);
                    const img = /^\[\[ binary data .*? (png|jpe?g|webp|gif|bmp) (\d+x\d+) \]\]$/.exec(body);
                    out.push({ id, line, text: img ? img[1] + " " + img[2].replace("x", "×") : body, image: img ? root.clipCache + "/" + id + "." + img[1] : "",
                               secret: !img && root.looksSecret(body) });
                }
                root.clips = out;
                root.clipsLoaded = true;
                // thumbnails for the newest pictures that don't have one yet; any other file there goes (a
                // picture deleted from the history, or past the newest: they were kept until logout).
                // (only in a folder ending in /clips: never anything else, whatever it's given)
                const want = out.filter(c => c.image).slice(0, 24).map(c => c.id + " " + c.image);
                if (!thumbs.running) {
                    thumbs.command = ["sh", "-c", 'd=$1; shift; case "$d" in */ostrobar/clips) ;; *) exit 1 ;; esac; mkdir -p "$d"; chmod 700 "$d"; keep=" "; '
                                      + 'while [ $# -gt 1 ]; do keep="$keep$2 "; [ -s "$2" ] || cliphist decode "$1" > "$2"; [ -s "$2" ] && echo "$2"; shift 2; done; '
                                      + 'for f in "$d"/*; do [ -f "$f" ] || continue; case "$keep" in *" $f "*) ;; *) rm -f -- "$f" ;; esac; done',
                                      "sh", root.clipCache].concat(want.length ? want.join(" ").split(" ") : []);
                    thumbs.running = true;
                }
            }
        }
        onExited: code => { if (code !== 0) { root.clips = []; root.clipsLoaded = true } }
    }
    // the thumbnails there are (a row shows its picture only once the file is written)
    property var thumbsReady: ({})
    Process {
        id: thumbs
        stdout: SplitParser { onRead: path => { const t = Object.assign({}, root.thumbsReady); t[path] = true; root.thumbsReady = t } }
    }
    // copy an entry back (cliphist decode → wl-copy; keeps pictures pictures)
    function pasteClip(c) {
        Quickshell.execDetached(["sh", "-c", 'cliphist decode "$1" | wl-copy', "sh", c.id]);
        copied(c.image ? "" : c.text);
    }
    function deleteClip(c) {
        Quickshell.execDetached(["sh", "-c", 'printf "%s\n" "$1" | cliphist delete; rm -f "$2"', "sh", c.line, c.image]);
        clips = clips.filter(x => x.id !== c.id);
    }

    // ── clipboard ──
    signal copied(string text)
    function copy(text, remember) {
        Quickshell.execDetached(["wl-copy", "--", text]);
        if (remember) cfg.recent = [text].concat(cfg.recent.filter(c => c !== text)).slice(0, 48);
        copied(text);
    }

    IpcHandler {
        target: "launcher"
        function toggle(): void { root.toggleRequested("") }
        // an unknown tab name does nothing (it used to open the launcher anyway)
        function mode(tab: string): void { if (["apps", "emoji", "symbols", "kaomoji", "clipboard"].includes(tab)) root.toggleRequested(tab) }
        function search(text: string): void { root.searchRequested(text) }
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("launcher", () => Language.t("launcher.which_apps_you_start_how_often"), () => { cfg.launches = {}; cfg.recent = [] }) }

}
