pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Where the bar is: a place name and its coordinates, for whatever needs it (the weather pill's
// forecast, the theme rules' sunrise and sunset), so no part of the bar reads another's settings.
// It's your config's "location": { "name", "lat", "lon" } (Stockholm city centre by default, in
// config.default.json); the weather pill's setup finds a place by name. Set it from a script with
//   qs -p ~/.config/quickshell/ostrobar ipc call location set Berlin 52.5244 13.4105
// (or the weather pill's `ipc call weather setLocation …`, which comes here): written into your config.
Singleton {
    id: root

    readonly property var place: {
        const l = Config.data.location;
        return l && typeof l === "object" && isFinite(l.lat) && isFinite(l.lon) ? l : { name: "Stockholm", lat: 59.33, lon: 18.07 };
    }
    readonly property string name: place.name ?? ""
    readonly property real lat: place.lat
    readonly property real lon: place.lon
    function set(name, lat, lon) {
        if (!isFinite(lat) || !isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) {
            console.warn(`location: ${lat}, ${lon} isn't a place`);
            return;
        }
        Config.setValue("location", { name: name, lat: lat, lon: lon });
    }

    // ── home: where you live, an address rather than a town (config's "home": { "name", "lat", "lon" },
    // none by default). Set in the calendar (⌂ beside an event's place) or by script:
    //   qs -p ~/.config/quickshell/ostrobar ipc call location setHome "Storgatan 1" 59.33 18.06
    // null: none set. ──
    readonly property var home: {
        const h = Config.data.home;
        return h && typeof h === "object" && isFinite(h.lat) && isFinite(h.lon) ? h : null;
    }
    function setHome(name, lat, lon) {
        if (!isFinite(lat) || !isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) {
            console.warn(`location: home ${lat}, ${lon} isn't a place`);
            return;
        }
        Config.setValue("home", { name: String(name ?? "").slice(0, 200), lat: +(+lat).toFixed(6), lon: +(+lon).toFixed(6) });
    }
    function clearHome() { Config.setValue("home", null) }
    // a place is home when it's within ~50 m of it
    function isHome(lat, lon) {
        return home !== null && Math.abs(home.lat - lat) < 0.0005 && Math.abs(home.lon - lon) < 0.0005 / Math.max(0.1, Math.cos(lat * Math.PI / 180));
    }

    // Before the place was in the config it was kept in Quickshell's state dir (location.json, and
    // before that the weather pill's weather.json): taken into your config once, when yours has none.
    FileView { id: older; path: Quickshell.statePath("location.json"); printErrors: false; onLoaded: root.fromOlder(this) }
    FileView { id: oldest; path: Quickshell.statePath("weather.json"); printErrors: false; onLoaded: if (!older.loaded) root.fromOlder(this) }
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
        function get(): string { return `${root.name} ${root.lat} ${root.lon}` }
        function setHome(name: string, lat: real, lon: real): void { root.setHome(name, lat, lon) }
        function home(): string { return root.home ? `${root.home.name} ${root.home.lat} ${root.home.lon}` : "" }
        function clearHome(): void { root.clearHome() }
    }
}
