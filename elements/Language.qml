pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// The language for the whole bar. Text is asked for by key and looked up in the language's file:
//   Language.t("bar.close")                                → "Stäng"            (when the language is Swedish)
//   Language.t("clock.closes_in_s", { seconds_left: 42 })  → "stängs om 42 s"
// Anything missing from the file (or "") is shown in English (en.json). How, below ("text by key");
// adding a language: languages/README.md.
// Which language: config.json's "language" (a file name in languages/, "sv", "en", …), also chosen
// in the settings card. `qs -p ~/.config/quickshell/ostrobar ipc call lang set en` switches for now
// and is remembered across restarts, until config.json's "language" changes, which then wins
// again (like the theme). A language without a file leaves the bar on the one it had.
Singleton {
    id: root

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    StateFile {
        id: file
        name: "lang.json"
        blockLoading: true
        // follow config.json only once this is read: before that fromConfig is still empty, and
        // the config would win over a language switched with ipc at every start
        onLoaded: { root.stateRead = true; root.followConfig() }
        onLoadFailed: { root.stateRead = true; root.followConfig() }
        JsonAdapter {
            id: cfg
            property string lang: "en"
            property string fromConfig: ""      // config.json's "language" when it was last followed
        }
    }
    readonly property string lang: cfg.lang
    property bool stateRead: false
    function followConfig() {
        const want = Config.language;
        if (!stateRead || !want || want === cfg.fromConfig) return;
        cfg.fromConfig = want;
        setLang(want, "config.json");
    }
    // a file name in languages/ (letters, - and _), nothing that could point elsewhere
    function setLang(code, from) {
        if (/^[A-Za-z][A-Za-z_-]*$/.test(code)) cfg.lang = code;
        else console.warn(`${from}: "${code}" isn't a language name (a file in languages/)`);
    }
    Connections { target: Config; function onLanguageChanged() { root.followConfig() } }

    // the language's file: its name, its locale and the bar's words ("text")
    property var pack: ({})
    property string lastGood: ""            // a language without a file leaves the bar on this one
    BarFile {
        id: packFile
        path: Quickshell.shellPath(`languages/${root.lang}.json`)
        onLoaded: { root.pack = Config.parse(text(), root.pack, `languages/${root.lang}.json`, this); root.lastGood = root.lang }
        onFailed: err => {
            console.warn(`language "${root.lang}": can't read languages/${root.lang}.json (${err})`);
            if (root.lastGood && root.lastGood !== root.lang) cfg.lang = root.lastGood;
        }
    }
    Component.onCompleted: {
        const s = packFile.text();
        if (s) { pack = Config.parse(s, pack, `languages/${lang}.json`); lastGood = lang }
        const e = enFile.text();                    // (the bar's English and the pills', now: see readImports)
        if (e) enPack = Config.parse(e, enPack, "languages/en.json");
        readImports();
    }
    // dates, month and day names follow the language
    readonly property var locale: Qt.locale(pack.locale ?? "en_GB")

    // ── text by key: a pill's own words, in pills/<name>/languages/<code>.json ──
    //   Language.t("mail.notification.reply_placeholder", { name: "Ann" })   "Reply to {name}…" → "Svara Ann…"
    //   Language.t("updates.count", { count: 3 })     a plural entry: the form the number takes ({count} in it)
    // The key's first part is the pill (its folder's name), or "bar" for the bar's own words
    // (languages/<code>.json "text": OK, Cancel …); the rest names the text in that file's "text".
    // Looked up in the language's file, then the pill's en.json (the source), else the key is shown
    // and the log says so. A pill uses only its own keys and the bar's (tests/languagekeys_test.py).
    // How the files look and how to add a language: languages/README.md.
    readonly property var keyShape: /^([a-z][A-Za-z0-9]*)\.([A-Za-z0-9_]+(?:\.[A-Za-z0-9_]+)*)$/
    // every pill folder there (pillset/Imports.qml, written before the bar loads). Read at once when
    // this is made, and each pill's files as soon as its reader is made (text(), not onLoaded, which
    // comes a moment later): the pills ask for their words while the bar loads, before any onLoaded
    property var pillNames: []
    BarFile {
        id: importsFile
        path: Quickshell.shellPath("pillset/Imports.qml")
        onLoaded: root.readImports()
    }
    function readImports() {
        const names = [], rx = /^import qs\.pills\.(\w+)\s*$/gm, src = importsFile.text();
        for (let m = rx.exec(src); m; m = rx.exec(src)) names.push(m[1]);
        names.sort();
        if (JSON.stringify(names) !== JSON.stringify(pillNames)) pillNames = names;
    }
    property var pillText: ({})             // pill → { here: its file's "text" in the language, en: in en.json }
    function setPillText(name, which, text) {
        const all = Object.assign({}, pillText), mine = Object.assign({}, all[name] ?? {});
        if (text) mine[which] = text; else delete mine[which];
        all[name] = mine;
        pillText = all;
    }
    Instantiator {
        model: root.pillNames
        delegate: QtObject {
            id: pill
            required property string modelData
            readonly property string folder: `pills/${modelData}/languages/`
            property BarFile here: BarFile {
                path: root.lang === "en" ? "" : Quickshell.shellPath(pill.folder + root.lang + ".json")
                onLoaded: root.setPillText(pill.modelData, "here", Config.parse(text(), { text: root.pillText[pill.modelData]?.here }, pill.folder + root.lang + ".json", this).text)
                onFailed: root.setPillText(pill.modelData, "here", null)
                onPathChanged: if (!path) root.setPillText(pill.modelData, "here", null)
            }
            property BarFile en: BarFile {
                path: Quickshell.shellPath(pill.folder + "en.json")
                onLoaded: root.setPillText(pill.modelData, "en", Config.parse(text(), { text: root.pillText[pill.modelData]?.en }, pill.folder + "en.json", this).text)
                onFailed: root.setPillText(pill.modelData, "en", null)
            }
            // (read now: see readImports)
            Component.onCompleted: {
                const e = en.text(), h = here.path ? here.text() : "";
                if (e) root.setPillText(modelData, "en", Config.parse(e, {}, folder + "en.json").text);
                if (h) root.setPillText(modelData, "here", Config.parse(h, {}, folder + root.lang + ".json").text);
            }
        }
        onObjectRemoved: (index, object) => { const all = Object.assign({}, root.pillText); delete all[object.modelData]; root.pillText = all }
    }
    // the bar's own keyed words in English (languages/en.json "text"), where the language lacks one
    property var enPack: ({})
    BarFile {
        id: enFile
        path: Quickshell.shellPath("languages/en.json")
        onLoaded: root.enPack = Config.parse(text(), root.enPack, "languages/en.json", this)
    }
    property var warned: ({})               // keys already said to be missing (once each)
    // a pill's words from its <Name>Config.json (part: "about", "gives", "extra.weather.now"), in the
    // bar's language: its languages/<code>.json "config.<part>", else the English given (the file's)
    // a pill's words for one of its settings, in its languages/<code>.json (else en.json):
    // "setting.<key>" its name, "setting.<key>.note" what it does, "setting.<key>.option.<value>" a
    // listed value's name (optionKey: "" → "empty", other than letters, digits and _ → _),
    // "setting.<key>.option.<value>.note" what that value does (optional).
    // "": the pill has none yet (⚙ then shows the key and its Config.json comment)
    function pillSetting(pill, key, part) {
        const k = "setting." + key + (part ? "." + part : "");
        const here = pillText[pill]?.here?.[k], en = pillText[pill]?.en?.[k];
        return typeof here === "string" && here !== "" ? here : typeof en === "string" ? en : "";
    }
    // a pill's name as people read it: its languages' "pill_name", else its folder's name
    function pillName(pill) {
        const here = pillText[pill]?.here?.pill_name, en = pillText[pill]?.en?.pill_name;
        return typeof here === "string" && here !== "" ? here : typeof en === "string" && en !== "" ? en : pill;
    }
    function optionKey(v) { return String(v) === "" ? "empty" : String(v).replace(/[^A-Za-z0-9_]/g, "_") }
    function pillConfig(pill, part, english) {
        const t = pillText[pill]?.here?.["config." + part];
        return typeof t === "string" && t !== "" ? t : (english ?? "");
    }
    // asked before Component.onCompleted (Config's problems, while the bar starts): read the bar's
    // files now. Not through Config.parse: Config may be the one still being made and asking.
    property bool barRead: false
    function readBarNow() {
        barRead = true;
        const e = enFile.text(), h = packFile.text();
        if (e && enPack.text === undefined) enPack = loose(e);
        if (h && pack.text === undefined) pack = loose(h);
    }
    // JSON with // comments and trailing commas (the language files), {} if it doesn't read
    function loose(s) {
        let out = "", i = 0;
        while (i < s.length) {
            const c = s[i];
            if (c === '"') {
                let j = i + 1;
                while (j < s.length && s[j] !== '"') j += s[j] === "\\" ? 2 : 1;
                out += s.slice(i, j + 1); i = j + 1;
            } else if (c === "/" && s[i + 1] === "/") {
                while (i < s.length && s[i] !== "\n") i++;
            } else { out += c; i++ }
        }
        try { return JSON.parse(out.replace(/,(\s*[}\]])/g, "$1")) } catch (err) { return {} }
    }
    function byKey(s, vars) {
        const m = keyShape.exec(s);
        if (m[1] === "bar" && !barRead && enPack.text === undefined) readBarNow();
        const here = m[1] === "bar" ? pack.text : pillText[m[1]]?.here;
        const en = m[1] === "bar" ? enPack.text : pillText[m[1]]?.en;
        let e = here?.[m[2]], lang = root.lang;
        if (e === undefined || e === "" || (typeof e === "object" && !Object.keys(e).length)) { e = en?.[m[2]]; lang = "en" }
        if (e === undefined || e === "") {
            if (!warned[s]) {
                warned[s] = true;
                console.warn(`text: "${s}" isn't in ${m[1] === "bar" ? "languages" : "pills/" + m[1] + "/languages"}/en.json`);
            }
            return s;
        }
        if (typeof e === "object") e = e[pluralOf(Number(vars?.count ?? 0), lang)] ?? e.other ?? s;
        return fill(String(e), vars);
    }
    // {name} → vars.name; a number with decimals as the language writes it ("2,4")
    function fill(r, vars) {
        if (!vars || typeof vars !== "object") return r;
        return r.replace(/\{(\w+)\}/g, (all, name) => {
            if (!(name in vars)) return all;
            const v = vars[name];
            return typeof v === "number" && !Number.isInteger(v) ? root.locale.toString(v, "f", 1) : String(v);
        });
    }
    // a key in the language (byKey); anything else is shown as it is (a name, a word from a file)
    function t(s, vars) { return keyShape.test(s) ? byKey(s, vars) : s }
    // which form a number takes in the bar's language, or in this one (CLDR's rules, for whole numbers)
    function pluralOf(count, language) {
        const i = Math.floor(Math.abs(count)), lang = (language || root.lang).split(/[_-]/)[0];
        if (lang === "ja") return "other";
        if (lang === "fr") return i <= 1 ? "one" : "other";
        if (lang === "is") return i % 10 === 1 && i % 100 !== 11 ? "one" : "other";
        if (lang === "pl") return i === 1 ? "one" : i % 10 >= 2 && i % 10 <= 4 && !(i % 100 >= 12 && i % 100 <= 14) ? "few" : "many";
        if (lang === "ro") return i === 1 ? "one" : i === 0 || (i % 100 >= 2 && i % 100 <= 19) ? "few" : "other";
        return i === 1 ? "one" : "other";
    }
    // "tisdag 17 november" → "Tisdag 17 november"
    function cap(s) { return s ? s.charAt(0).toUpperCase() + s.slice(1) : s }
    // two digits ("07"), and a time of day as "HH:MM" from ms, always 24 h: for other programs (khal).
    // What people read goes through DateTime.time (config.json's "dateTime")
    function pad(n) { return String(n).padStart(2, "0") }
    function hhmm(ms) { const d = new Date(ms); return pad(d.getHours()) + ":" + pad(d.getMinutes()) }

    IpcHandler {
        target: "lang"
        function set(code: string): void { root.setLang(code, "ipc") }
        function get(): string { return root.lang }
        // a key's text as the bar shows it; tWith: its values as JSON ('{"count": 3}')
        function t(text: string): string { return root.t(text) }
        function tWith(text: string, values: string): string {
            try { return root.t(text, JSON.parse(values)) } catch (e) { return `${e}` }
        }
    }
}
