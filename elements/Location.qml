pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Where the bar is: a place name and its coordinates, for whatever needs it (the weather pill's
// forecast, the automations' sunrise and sunset), so no part of the bar reads another's settings.
// It's your config's "location": { "name", "lat", "lon" } (Stockholm city centre by default, in
// config.default.json); the weather pill's setup finds a place by name. Set it from a script with
//   qs -p ~/.config/quickshell/ostrobar ipc call location set Berlin 52.5244 13.4105
// (or the weather pill's `ipc call weather setLocation …`, which comes here): written into your config.
Singleton {
    id: root

    // ── your places, kept in the keyring (elements/scripts/privateplace.py): config.json says "keyring"
    // for one kept there, read from the keyring at start; one still written out there is moved into the
    // keyring once. No keyring (none running, secret-tool not installed): it stays in config.json, and a
    // notification says so once. ──
    readonly property string keeper: Quickshell.shellPath("elements/scripts/privateplace.py")
    property var kept: ({})                 // { location, home } read from the keyring
    property var asked: ({})                // { location, home }: read from the keyring once
    function stored(key) {
        const v = Config.data[key];
        if (key === "location" && v === "home") return stored("home");     // (atHome)
        if (v === "keyring") return kept[key] ?? null;
        return v && typeof v === "object" && isFinite(v.lat) && isFinite(v.lon) ? v : null;
    }
    // false while a place kept in the keyring hasn't been read yet (the bar's place is Stockholm's until then)
    readonly property bool ready: (Config.data.location !== "keyring" || "location" in kept)
                                  && (Config.data.home !== "keyring" || "home" in kept)
    onReadyChanged: if (ready) Qt.callLater(moveOut)
    Connections {
        target: Config
        function onDataChanged() { root.readKept() }
    }
    Component.onCompleted: readKept()
    function readKept() {
        for (const key of Config.keyringKeys)
            if (Config.data[key] === "keyring" && !asked[key]) {
                asked = Object.assign({}, asked, { [key]: true });
                run(["get", key, "120"], "", (ok, out) => {
                    let p = null;
                    try { p = ok ? JSON.parse(out) : null } catch (e) {}
                    kept = Object.assign({}, kept, { [key]: p });
                    if (!p) console.warn(`location: your ${key} isn't in the keyring (or it wasn't unlocked)`);
                });
            }
        if (ready) Qt.callLater(moveOut);
    }
    // one still written out in your config: into the keyring, the config only says "keyring" then
    property bool movedOut: false
    function moveOut() {
        if (movedOut || Config.ownFrom === "") return;
        movedOut = true;
        for (const key of Config.keyringKeys) {
            const v = Config.own[key];
            if (v && typeof v === "object" && isFinite(v.lat) && isFinite(v.lon)) keep(key, v);
        }
    }
    // a place of yours: into the keyring, else into config.json. One write a key at a time: a place set
    // while one is being written waits, and only the newest waiting one is written next (two at once:
    // the one that finished last was kept, not the one set last)
    property var putting: ({})              // key → a write running
    property var waiting: ({})              // key → the place to write after it
    function keep(key, p) {
        const v = { name: String(p.name ?? "").slice(0, 200), lat: +(+p.lat).toFixed(6), lon: +(+p.lon).toFixed(6) };
        if (putting[key]) { waiting[key] = v; return }
        putting[key] = true;
        run(["put", key], JSON.stringify(v), (ok, out, code) => {
            putting[key] = false;
            const next = waiting[key];
            delete waiting[key];
            if (next) { keep(key, next); return }       // (a newer one: this one's outcome doesn't count)
            if (ok) {
                kept = Object.assign({}, kept, { [key]: v });
                asked = Object.assign({}, asked, { [key]: true });
                Config.setValue(key, "keyring");
                return;
            }
            Config.setValue(key, v);
            if (warned[key]) return;
            warned = Object.assign({}, warned, { [key]: true });
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", Language.t("bar.your_place_is_kept_as_plain"), code === 3
                ? Language.t("bar.the_keyring_wasn_t_unlocked_it")
                : Language.t("bar.there_s_no_keyring_to_keep")]);
        });
    }
    property var warned: ({})
    function run(args, input, done) {
        const p = runner.createObject(root, { command: ["python3", "-I", keeper].concat(args), input: input, done: done });
        p.running = true;
    }
    Component {
        id: runner
        Process {
            property string input: ""
            property var done
            stdinEnabled: input !== ""
            stdout: StdioCollector { id: out }
            onStarted: if (input !== "") { write(input); stdinEnabled = false }
            onExited: code => { done(code === 0, out.text, code); destroy() }
        }
    }

    readonly property var place: stored("location") ?? { name: "Stockholm", lat: 59.33, lon: 18.07 }
    // config "location": "home": the bar's place is your home (a computer that stays put): one place, one
    // keyring read at start, not two. A place set (set(), the weather's setup) is the bar's own again.
    readonly property bool atHome: Config.data.location === "home"
    function setAtHome(on) {
        if (on === atHome) return;
        if (on) { if (home) Config.setValue("location", "home"); return }
        keep("location", place);            // its own again: where it is now (your home), to move later
    }
    readonly property string name: called(place.name ?? "", place.lat, place.lon)
    readonly property real lat: place.lat
    readonly property real lon: place.lon

    // sunrise and sunset (ms) on the day of `day` (a Date) at the bar's place (the automations' "sunrise", the
    // calendar's day): NOAA's simplified algorithm, ±1–2 min,
    // as in pills/weather/scripts/weather.py. Polar day or night → NaN.
    function sunTimes(day) {
        const utc = Date.UTC(day.getFullYear(), day.getMonth(), day.getDate());
        const n = Math.round((utc - Date.UTC(day.getFullYear(), 0, 1)) / 86400000) + 1;
        const g = 2 * Math.PI / 365 * (n - 1);
        const eqt = 229.18 * (0.000075 + 0.001868 * Math.cos(g) - 0.032077 * Math.sin(g)
                              - 0.014615 * Math.cos(2 * g) - 0.040849 * Math.sin(2 * g));
        const decl = 0.006918 - 0.399912 * Math.cos(g) + 0.070257 * Math.sin(g) - 0.006758 * Math.cos(2 * g)
                     + 0.000907 * Math.sin(2 * g) - 0.002697 * Math.cos(3 * g) + 0.00148 * Math.sin(3 * g);
        const la = lat * Math.PI / 180;
        const c = Math.cos(90.833 * Math.PI / 180) / (Math.cos(la) * Math.cos(decl)) - Math.tan(la) * Math.tan(decl);
        if (c > 1 || c < -1) return { rise: NaN, set: NaN };
        const ha = Math.acos(c) * 180 / Math.PI;
        return { rise: utc + (720 - 4 * (lon + ha) - eqt) * 60000, set: utc + (720 - 4 * (lon - ha) - eqt) * 60000 };
    }
    function set(name, lat, lon) {
        if (!isFinite(lat) || !isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) {
            console.warn(`location: ${lat}, ${lon} isn't a place`);
            return;
        }
        keep("location", { name: name, lat: lat, lon: lon });
    }

    // ── home: where you live, an address rather than a town (config's "home", none by default). Set on
    // the map (⌂ beside a place) or by script:
    //   qs -p ~/.config/quickshell/ostrobar ipc call location setHome "Storgatan 1" 59.33 18.06
    // null: none set. ──
    readonly property var home: stored("home")
    function setHome(name, lat, lon) {
        if (!isFinite(lat) || !isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) {
            console.warn(`location: home ${lat}, ${lon} isn't a place`);
            return;
        }
        keep("home", { name: name, lat: lat, lon: lon });
    }
    // forget your places (Privacy.forgetAll): out of the keyring and config.json, the older files they
    // came from too (else they'd be taken in again); the bar's place back to its default
    function forget() {
        moved = true;
        Quickshell.execDetached(["rm", "-f", Paths.shellState("location.json"), Paths.shellState("weather.json")]);
        for (const key of Config.keyringKeys) {
            run(["clear", key], "", () => {});
            Config.setValue(key, null);
        }
        kept = {};
    }
    function clearHome() {
        if (atHome && home) keep("location", home);         // the bar stays where it was
        if (Config.data.home === "keyring") run(["clear", "home"], "", () => {});
        kept = Object.assign({}, kept, { home: null });
        Config.setValue("home", null);
    }

    // ── what a service is told: your home only to about 200 m with config "roundHome" (a grid of its own,
    // so asking again gives the same square, not a new guess around the house); any other place as it is.
    // Every call that sends a place out goes through here (docs/reference/privacy.md) ──
    function outward(lat, lon) {
        if (!(Config.data.roundHome === true && isHome(lat, lon))) return { lat: lat, lon: lon };
        // (home's own square, whichever point near it was asked about)
        const step = 0.0018;                                            // ≈ 200 m of latitude
        const lonStep = step / Math.max(0.1, Math.cos(home.lat * Math.PI / 180));
        return { lat: +((Math.floor(home.lat / step) + 0.5) * step).toFixed(5),
                 lon: +((Math.floor(home.lon / lonStep) + 0.5) * lonStep).toFixed(5) };
    }
    // a place is home when it's within ~50 m of it
    function isHome(lat, lon) {
        return home !== null && Math.abs(home.lat - lat) < 0.0005 && Math.abs(home.lon - lon) < 0.0005 / Math.max(0.1, Math.cos(lat * Math.PI / 180));
    }

    // what a place is called wherever it's shown or sent: home by that word, never its address
    function called(name, lat, lon) { return isHome(lat, lon) ? Language.t("bar.home") : name }

    // Before the place was in the config it was kept in Quickshell's state dir (location.json, and
    // before that the weather pill's weather.json): taken into your config once, when yours has none.
    FileView { id: older; path: Paths.shellState("location.json"); printErrors: false; onLoaded: root.fromOlder(this) }
    FileView { id: oldest; path: Paths.shellState("weather.json"); printErrors: false; onLoaded: if (!older.loaded) root.fromOlder(this) }
    property bool moved: false
    function fromOlder(f) {
        // only once your config has been read (else it would look empty), and never over a place of yours
        if (moved || Config.ownFrom === "" || "location" in Config.own) return;
        const j = Config.parse(f.text(), null, f.path);
        if (!j || !isFinite(j.lat) || !isFinite(j.lon)) return;
        moved = true;
        const d = Config.defaults.location ?? {};
        if (j.lat !== d.lat || j.lon !== d.lon || (j.name ?? "") !== (d.name ?? "")) set(j.name ?? "", j.lat, j.lon);
    }

    IpcHandler {
        target: "location"
        function set(name: string, lat: real, lon: real): void { root.set(name, lat, lon) }
        function get(): string { return `${root.place.name ?? ""} ${root.lat} ${root.lon}` }
        function setHome(name: string, lat: real, lon: real): void { root.setHome(name, lat, lon) }
        function home(): string { return root.home ? `${root.home.name} ${root.home.lat} ${root.home.lon}` : "" }
        function clearHome(): void { root.clearHome() }
        function atHome(on: bool): void { root.setAtHome(on) }
    }
}
