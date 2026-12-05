pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import QtPositioning
import qs.elements

// The map pill's backend (Atlas: QtLocation's map type is called Map): what's searched, the place chosen, the route; scripts/atlas.py asks the services
// (search as you type, "what's here", routes by car, bike, on foot and by public transport). The map
// takes places from other pills and from outside (Share: "atlas.show", only shows them).
//   qs -p ~/.config/quickshell/ostrobar ipc call atlas open "geo:59.33,18.07?q=Riksdagen"
Singleton {
    id: root
    readonly property string script: Quickshell.shellPath("pills/atlas/scripts/atlas.py")

    // where the map looks first: the place chosen, else the bar's own place (config "location")
    property var place: null                // { lat, lon, name, detail } chosen (a result, a click, a share)
    readonly property var home: Location.lat || Location.lon ? { lat: Location.lat, lon: Location.lon, name: Location.name } : { lat: 59.3293, lon: 18.0686, name: "" }
    signal showRequested                     // a place came: the pill opens on it
    signal toggleRequested                   // ipc: open or close

    // ── where am I: geoclue (the system's location service, from Wi-Fi networks around), asked once a
    // time; without it (not installed, not allowed for the bar, no Wi-Fi: a desktop) the bar's own place ──
    property var here: null                 // { lat, lon, name } found, or null
    property bool locating: false
    property string locateNote: ""          // why it's the bar's place instead
    signal located
    function locate() {
        locateNote = "";
        if (!gps.valid) { useHome(L.t("This computer can't tell where it is (geoclue): the bar's place")); return }
        locating = true;
        gps.update(20000);
    }
    function useHome(note) {
        locating = false;
        locateNote = note;
        here = { lat: home.lat, lon: home.lon, name: home.name || L.t("your place") };
        from = null;
        located();
    }
    PositionSource {
        id: gps
        name: "geoclue2"
        active: false
        PluginParameter { name: "desktopId"; value: "ostrobar" }
        onPositionChanged: {
            const c = position.coordinate;
            if (!root.locating || !c.isValid) return;
            root.locating = false;
            root.here = { lat: c.latitude, lon: c.longitude, name: L.t("Where you are") };
            root.from = root.here;
            root.located();
        }
        onSourceErrorChanged: if (sourceError !== PositionSource.NoError && root.locating)
            root.useHome(L.t("This computer can't tell where it is (geoclue): the bar's place"))
    }

    // ── search as you type (a moment after the last key) ──
    property string query: ""
    property var results: []
    property string searchError: ""
    property bool searching: false
    function search(q, near) {
        query = q;
        if (q.trim().length < 3) { results = []; searchError = ""; return }
        // (a place { lat, lon } or the map's centre, a QtPositioning coordinate: latitude, longitude)
        typing.near = near ? { lat: near.lat ?? near.latitude, lon: near.lon ?? near.longitude } : null;
        typing.restart();
    }
    Timer { id: typing; property var near: null; interval: 350; onTriggered: root.run("search", ["--q", root.query].concat(near ? ["--near", near.lat + "," + near.lon] : [])) }
    function choose(p) { place = p; route = null; routeError = "" }

    // ── what's here (a right click on the map) ──
    function whatsHere(lat, lon) {
        choose({ lat: lat, lon: lon, name: L.t("Here"), detail: "" });
        run("reverse", ["--at", lat + "," + lon]);
    }

    // ── a route: from (the bar's place unless chosen) to the place, by car | bike | walk | transit ──
    property var from: null                 // null: the bar's place
    property string mode: "car"
    property var route: null
    property string routeError: ""
    property bool routing: false
    function plan(m) {
        if (m) mode = m;
        if (!place) return;
        const a = from ?? home;
        route = null; routeError = "";
        routing = true;
        run("route", ["--from", a.lat + "," + a.lon, "--to", place.lat + "," + place.lon, "--mode", mode]);
    }
    function clearRoute() { route = null; routeError = ""; from = null }
    // the start of routes: a place (the route there from the place chosen next), or null: the bar's place
    function setStart(p) { from = p ? { lat: p.lat, lon: p.lon, name: p.name } : null; route = null; routeError = "" }

    // ── the script (one at a time per kind: a newer search wins) ──
    function run(cmd, args) {
        const proc = cmd === "route" ? routeProc : cmd === "reverse" ? reverseProc : searchProc;
        if (cmd === "search") searching = true;
        proc.command = ["python3", "-I", script, cmd].concat(args, ["--lang", L.lang]);
        proc.running = false;
        proc.running = true;
    }
    Process {
        id: searchProc
        stdout: StdioCollector { onStreamFinished: {
            root.searching = false;
            try { const d = JSON.parse(text); root.results = d.ok ? d.places : []; root.searchError = d.ok ? "" : d.error }
            catch (e) { root.searchError = String(e) }
        } }
    }
    Process {
        id: reverseProc
        stdout: StdioCollector { onStreamFinished: {
            try {
                const d = JSON.parse(text);
                if (d.ok && d.places.length && root.place) root.place = Object.assign({}, d.places[0], { lat: root.place.lat, lon: root.place.lon });
            } catch (e) {}
        } }
    }
    Process {
        id: routeProc
        stdout: StdioCollector { onStreamFinished: {
            root.routing = false;
            try {
                const d = JSON.parse(text);
                if (!d.ok) { root.routeError = d.error; return }
                if (!d.route.shape.length) { root.routeError = L.t("No route found"); return }
                root.route = d.route;
            } catch (e) { root.routeError = String(e) }
        } }
    }

    // ── places from other pills and from outside: shown (Share.place reads and checks them) ──
    function show(text, label) {
        const p = Share.place(text);
        if (!p) return false;
        choose({ lat: p.lat, lon: p.lon, name: p.label || label || L.t("Shared place"), detail: "" });
        if (!p.label && !label) run("reverse", ["--at", p.lat + "," + p.lon]);
        showRequested();
        return true;
    }
    // a trip or route (GPX: Share.readGpx), shown as the route: its legs, the place it goes to
    function showTrip(text, label) {
        const t = Share.readGpx(text);
        if (!t) return false;
        const last = t.legs[t.legs.length - 1], end = last.shape[last.shape.length - 1];
        const iso = ms => ms ? new Date(ms).toISOString() : "";
        const first = t.legs.find(l => l.start)?.start ?? 0, done = [...t.legs].reverse().find(l => l.end)?.end ?? 0;
        place = { lat: end[0], lon: end[1], name: last.to || t.name || label || L.t("Shared place"), detail: "" };
        from = null; routeError = ""; mode = "transit";     // (the bus button lit: it's a public transport trip)
        route = { mode: "transit", distance: 0, duration: first && done > first ? (done - first) / 1000 : 0,
                  shape: [].concat(...t.legs.map(l => l.shape)), steps: [], credits: [],
                  legs: t.legs.map(l => ({ mode: l.walk ? "WALK" : l.mode, line: l.line, from: l.from, to: l.to,
                                           start: iso(l.start), end: iso(l.end), colour: "", headsign: "" })) };
        showRequested();
        return true;
    }
    Component.onCompleted: {
        Share.accept("atlas.show", { types: ["geo"], label: () => L.t("Map"), icon: "map", shows: true,
            receive: parcel => root.show(parcel.data, parcel.label) ? "" : null });
        Share.accept("atlas.route", { types: ["application/gpx+xml"], label: () => L.t("Map"), icon: "map", shows: true,
            receive: parcel => root.showTrip(parcel.data, parcel.label) ? "" : null });
    }

    // the time and distance of a route, in words
    function duration(s) {
        const m = Math.round(s / 60);
        return m < 60 ? L.t("%1 min", m) : L.t("%1 h %2 min", Math.floor(m / 60), m % 60);
    }
    function distance(m) { return m < 1000 ? L.t("%1 m", Math.round(m / 10) * 10) : L.t("%1 km", (m / 1000).toFixed(m < 10000 ? 1 : 0)) }

    IpcHandler {
        target: "atlas"
        function open(place: string): void { root.show(place, "") }     // a geo: link or a map link
        function toggle(): void { root.toggleRequested() }
    }
}
