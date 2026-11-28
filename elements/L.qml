pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Language for the whole bar. Text is written in English in the code and looked up in the
// language's file, languages/<code>.json ("strings"):
//   L.t("Today")                 → "Idag"            (when the language is Swedish)
//   L.t("closes in %1 s", 42)    → "stängs om 42 s"
// Anything missing from the file (or "") is shown in English. Adding a language: languages/README.md.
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

    // the language's file: its name, its locale and its strings
    property var pack: ({})
    property string lastGood: ""            // a language without a file leaves the bar on this one
    FileView {
        id: packFile
        path: Quickshell.shellPath(`languages/${root.lang}.json`)
        blockLoading: true
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: { root.pack = Config.parse(text(), root.pack, `languages/${root.lang}.json`); root.lastGood = root.lang }
        onLoadFailed: err => {
            console.warn(`language "${root.lang}": can't read languages/${root.lang}.json (${err})`);
            if (root.lastGood && root.lastGood !== root.lang) cfg.lang = root.lastGood;
        }
    }
    Component.onCompleted: { const s = packFile.text(); if (s) { pack = Config.parse(s, pack, `languages/${lang}.json`); lastGood = lang } }
    readonly property var strings: pack.strings ?? ({})
    // dates, month and day names follow the language
    readonly property var locale: Qt.locale(pack.locale ?? "en_GB")

    function t(s, ...args) {
        let r = strings[s] || s;
        args.forEach((a, i) => r = r.split("%" + (i + 1)).join(String(a)));
        return r;
    }
    // a text with a number in it, in the form the language uses for that number ("om 1 minut", "om 6
    // minuter"): L.n({ one: "in %1 minute", other: "in %1 minutes" }, n, …more). %1 is the number, %2 …
    // the rest. A language file translates it under its "other" text, as an object of forms named as
    // in CLDR: { "one": …, "few": …, "many": …, "other": … } (the ones its rule below uses)
    function n(forms, count, ...args) {
        const e = strings[forms.other];
        const form = pluralOf(count);
        let r = e && typeof e === "object" ? (e[form] ?? e.other ?? forms.other)
              : typeof e === "string" && e ? e : (forms[form] ?? forms.other);
        // (a number with decimals as the language writes it: "2,4")
        const shown = Number.isInteger(count) ? String(count) : root.locale.toString(count, "f", 1);
        [shown, ...args].forEach((a, i) => r = r.split("%" + (i + 1)).join(String(a)));
        return r;
    }
    // which form a number takes in the bar's language (CLDR's rules, for whole numbers)
    function pluralOf(count) {
        const i = Math.floor(Math.abs(count)), lang = root.lang.split(/[_-]/)[0];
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
    }
}
