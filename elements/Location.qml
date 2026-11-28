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
    }
}
