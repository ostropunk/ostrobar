pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import QtPositioning as Pos       // (qualified: its Location type would hide the bar's, elements/Location.qml)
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
    // the bar's home (config "home", elements/Location.qml): ⌂ in the card
    function isHome(lat, lon) { return Location.isHome(lat, lon) }
    function setHome(name, lat, lon) { Location.setHome(name, lat, lon) }
    readonly property var home: Location.lat || Location.lon ? { lat: Location.lat, lon: Location.lon, name: Location.name } : { lat: 59.3293, lon: 18.0686, name: "" }
    // you, when geoclue hasn't said (or isn't asked: locateMode "home"): your home (config "home"), else
    // the bar's place
    readonly property var yourHome: Location.home ? { lat: Location.home.lat, lon: Location.home.lon, name: Location.home.name || L.t("atlas.home") } : null
    readonly property var fallback: yourHome ?? home
    property string locateMode: "auto"      // the pill's setting "locate": "auto" (geoclue first) or "home"
    // where routes start and the map goes back to: where you were found, else the fallback
    readonly property var you: here ?? fallback

    // the map's view this session ({ lat, lon, zoom }: the card's map, as you left it); a new place or
    // route clears it, so the map opens on that instead
    property var view: null

    // ── the map's layers: other drawings of OpenStreetMap's data, each from a server of its own (the tile
    // numbers go after the address: z/x/y.png). All free to use lightly, their credit shown on the map;
    // no aerial photos (none free to use). The one chosen is kept this session. ──
    readonly property var osmCredit: ({ text: "© OpenStreetMap contributors", url: "https://www.openstreetmap.org/copyright" })
    readonly property var layers: [
        { id: "osm", name: L.t("atlas.standard"), icon: "map", url: "https://tile.openstreetmap.org/", max: 19, credits: [osmCredit] },
        { id: "topo", name: L.t("atlas.terrain"), icon: "terrain", url: "https://tile.opentopomap.org/", max: 17,
          credits: [osmCredit, { text: "OpenTopoMap (CC BY-SA)", url: "https://opentopomap.org/about" }] },
        { id: "cycle", name: L.t("atlas.cycling"), icon: "bike", url: "https://a.tile-cyclosm.openstreetmap.fr/cyclosm/", max: 20,
          credits: [osmCredit, { text: "CyclOSM", url: "https://www.cyclosm.org" }, { text: "OSM France", url: "https://www.openstreetmap.fr" }] },
        { id: "transit", name: L.t("atlas.public_transport"), icon: "bus", url: "https://tile.memomaps.de/tilegen/", max: 18,
          credits: [osmCredit, { text: "ÖPNVKarte, memomaps.de (CC BY-SA)", url: "https://memomaps.de" }] },
        { id: "hot", name: L.t("atlas.humanitarian"), icon: "people", url: "https://a.tile.openstreetmap.fr/hot/", max: 20,
          credits: [osmCredit, { text: "Humanitarian OSM Team", url: "https://www.hotosm.org" }, { text: "OSM France", url: "https://www.openstreetmap.fr" }] }
    ]
    property string layer: "osm"
    readonly property var currentLayer: layers.find(l => l.id === layer) ?? layers[0]

    // ── the standard layer in the theme's colours: OpenFreeMap's vector tiles drawn by MapLibre (the
    // package maplibre-native-qt), its style recoloured from the theme by scripts/atlas.py style (a file
    // in the cache). Without MapLibre, or until the file is made: OpenStreetMap's own tiles. ──
    // light or dark, chosen above the map (or ipc atlas scheme): "" the setting "scheme" (the pill's),
    // else "auto" (as the theme), "light", "dark"; kept while the bar runs, like the layer
    property string scheme: ""
    property string styleFile: ""           // the style for the colours asked last ("": none yet)
    property string styleFor: ""            // (those colours, as JSON: asked once each)
    property bool vector: false             // the pill's: the standard layer drawn from vector tiles now
    function makeStyle(colours) {
        if (colours === styleFor) return;
        styleFor = colours;
        styleProc.command = ["python3", "-I", script, "style", "--colors", colours];
        styleProc.running = false;
        styleProc.running = true;
    }
    Process {
        id: styleProc
        stdout: StdioCollector { onStreamFinished: {
            try { const d = JSON.parse(text); if (d.ok) root.styleFile = d.path }
            catch (e) {}                    // (none: the standard layer stays OpenStreetMap's tiles)
        } }
    }
    readonly property var vectorCredits: [osmCredit, { text: "OpenFreeMap", url: "https://openfreemap.org" },
                                          { text: "© OpenMapTiles", url: "https://www.openmaptiles.org" }]
    readonly property var layerCredits: vector && layer === "osm" ? vectorCredits : currentLayer.credits
    onPlaceChanged: view = null
    onRouteChanged: view = null
    signal showRequested                     // a place came: the pill opens on it
    signal toggleRequested                   // ipc: open or close

    // ── where am I: geoclue (the system's location service, from Wi-Fi networks around), asked once a
    // time; without it (not installed, not allowed for the bar, no Wi-Fi: a desktop) your home, else the
    // bar's own place. locateMode "home": your home always, geoclue not asked ──
    property var here: null                 // { lat, lon, name } found, or null
    property bool locating: false
    property string locateNote: ""          // why it's the bar's place instead
    signal located
    function locate() {
        locateNote = "";
        if (locateMode === "home" && yourHome) { useHome(""); return }
        if (!gps.valid) { useHome(cantTell()); return }
        locating = true;
        gps.update(20000);
    }
    function cantTell() {
        return yourHome ? L.t("atlas.this_computer_can_t_tell_where")
                        : L.t("atlas.this_computer_can_t_tell_where_2")
    }
    function useHome(note) {
        locating = false;
        locateNote = note;
        here = { lat: fallback.lat, lon: fallback.lon, name: fallback.name || L.t("atlas.your_place") };
        from = null;
        located();
    }
    Pos.PositionSource {
        id: gps
        name: "geoclue2"
        active: false
        Pos.PluginParameter { name: "desktopId"; value: "ostrobar" }
        onPositionChanged: {
            const c = position.coordinate;
            if (!root.locating || !c.isValid) return;
            root.locating = false;
            root.here = { lat: c.latitude, lon: c.longitude, name: L.t("atlas.where_you_are") };
            root.from = root.here;
            root.located();
        }
        onSourceErrorChanged: if (sourceError !== Pos.PositionSource.NoError && root.locating)
            root.useHome(root.cantTell())
    }

    // ── search as you type (a moment after the last key) ──
    property string query: ""
    property var results: []
    property string searchError: ""
    property bool searching: false
    function search(q, near) {
        query = q;
        if (q.trim().length < 3) { results = []; searchError = ""; searching = false; typing.stop(); stop("search"); return }
        // (a place { lat, lon } or the map's centre, a QtPositioning coordinate: latitude, longitude)
        typing.near = near ? { lat: near.lat ?? near.latitude, lon: near.lon ?? near.longitude } : null;
        typing.restart();
    }
    Timer { id: typing; property var near: null; interval: 350; onTriggered: root.find() }
    function find() {
        searching = true;
        run("search", ["--q", query].concat(typing.near ? ["--near", out(typing.near)] : []), text => {
            searching = false;
            const d = JSON.parse(text);
            results = d.ok ? d.places : []; searchError = d.ok ? "" : d.error;
        }, e => { searching = false; searchError = String(e) });
    }
    function choose(p) { place = p; dropRoute() }
    // forget it all (⚙ → Privacy): nothing chosen, found or remembered; the map's caches emptied
    function forget() {
        place = null; from = null; dropRoute(); here = null; view = null; locateNote = ""
        query = ""; results = [];
        Quickshell.execDetached(["sh", "-c", 'rm -rf "$1"/atlas "$1"/map', "forget", (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar"]);
    }
    // start over (the card's ⌖): no place, no route, the map back on you
    function reset() { place = null; from = null; dropRoute(); view = null; locate() }

    // ── what's here (a right click on the map) ──
    function whatsHere(lat, lon) {
        choose({ lat: lat, lon: lon, name: L.t("atlas.here"), detail: "" });
        nameIt(place);
    }
    // the name of the place chosen, looked up (a place clicked or sent without one): only while that
    // place is still the one chosen
    function nameIt(p) {
        run("reverse", ["--at", out(p)], text => {
            const d = JSON.parse(text);
            if (d.ok && d.places.length && place && place.lat === p.lat && place.lon === p.lon)
                place = Object.assign({}, d.places[0], { lat: p.lat, lon: p.lon });
        });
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
        const a = from ?? you;
        route = null; routeError = "";
        routing = true;
        run("route", ["--from", out(a), "--to", out(place), "--mode", mode], text => {
            routing = false;
            const d = JSON.parse(text);
            if (!d.ok) routeError = d.error;
            else if (!d.route.shape.length) routeError = L.t("atlas.no_route_found");
            else route = d.route;
        }, e => { routing = false; routeError = String(e) });
    }
    // no route, and the one being planned (for another place, start or way) not taken when it comes
    function dropRoute() { route = null; routeError = ""; routing = false; stop("route") }
    function clearRoute() { dropRoute(); from = null }
    // the start of routes: a place (the route there from the place chosen next), or null: you (`you`)
    function setStart(p) { from = p ? { lat: p.lat, lon: p.lon, name: p.name } : null; dropRoute() }

    // a place as a service is told it: "lat,lon", your home only to ~200 m with config "roundHome"
    // (Location.outward; docs/reference/privacy.md)
    function out(p) { const o = Location.outward(p.lat, p.lon); return o.lat + "," + o.lon }

    // ── the script: one run at a time per kind (search, reverse, route); a newer one stops the older,
    // whose answer is dropped. `apply(text)` takes the answer; `failed(e)` when it isn't JSON ──
    property var current: ({})
    function run(cmd, args, apply, failed) {
        stop(cmd);
        const proc = askProc.createObject(root, { kind: cmd, apply: apply, failed: failed ?? (() => {}) });
        current[cmd] = proc;
        proc.command = ["python3", "-I", script, cmd].concat(args, ["--lang", L.lang]);
        proc.running = true;
    }
    function stop(cmd) {
        const old = current[cmd];
        current[cmd] = null;
        if (old) old.running = false;       // (its answer is dropped: it isn't current; it goes when it's ended)
    }
    Component {
        id: askProc
        Process {
            property string kind
            property var apply
            property var failed
            stdout: StdioCollector { id: askOut }
            onExited: {
                if (root.current[kind] === this) {
                    root.current[kind] = null;
                    try { apply(askOut.text) } catch (e) { failed(e) }
                }
                destroy();
            }
        }
    }

    // ── "leave-by" (Share.ask; the calendar's leave in time): when to leave `from` (home) to be at `to` by
    // `arrive`, one route a way asked (walk, bike, car, transit: elements/scripts/routes.py --arrive) ──
    function leaveBy(q, reply) {
        const a = Share.place(q?.from), b = Share.place(q?.to);
        const modes = (q?.modes ?? []).filter(m => ["walk", "bike", "car", "transit"].includes(m));
        if (!a || !b || !modes.length || !(q.arrive > Date.now())) { reply(null); return }
        const found = [];
        let left = modes.length, failed = 0;
        for (const m of modes) {
            const proc = wayProc.createObject(root, { mode: m });
            proc.done = (o, answered) => {
                if (o) found.push(o);
                if (!answered) failed++;
                // ([]: no way there in time; null: the service didn't answer, nothing to say)
                if (--left === 0) reply(failed === modes.length ? null : found.sort((x, y) => y.leave - x.leave));
            };
            proc.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/routes.py"), "route",
                            "--from", out(a), "--to", out(b), "--mode", m,
                            "--arrive", new Date(q.arrive).toISOString(), "--lang", L.lang];
            proc.running = true;
        }
    }
    Component {
        id: wayProc
        Process {
            property string mode
            property var done
            stdout: StdioCollector { id: wayOut }
            onExited: {
                let o = null, answered = false;
                try {
                    const d = JSON.parse(wayOut.text);
                    answered = d.ok;                // (ok with no shape: no way there in time)
                    if (d.ok && d.route.shape.length && d.route.start)
                        o = { mode: mode, leave: Date.parse(d.route.start), duration: d.route.duration, label: "" };
                } catch (e) {}
                done(o, answered);
                destroy();
            }
        }
    }

    // ── places from other pills and from outside: shown (Share.place reads and checks them) ──
    function show(text, label) {
        const p = Share.place(text);
        if (!p) return false;
        choose({ lat: p.lat, lon: p.lon, name: p.label || label || L.t("atlas.shared_place"), detail: "" });
        if (!p.label && !label) nameIt(place);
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
        place = { lat: end[0], lon: end[1], name: last.to || t.name || label || L.t("atlas.shared_place"), detail: "" };
        from = null; routeError = ""; mode = "transit";     // (the bus button lit: it's a public transport trip)
        route = { mode: "transit", distance: 0, duration: first && done > first ? (done - first) / 1000 : 0,
                  shape: [].concat(...t.legs.map(l => l.shape)), steps: [], credits: [],
                  legs: t.legs.map(l => ({ mode: l.walk ? "WALK" : l.mode, line: l.line, from: l.from, to: l.to,
                                           start: iso(l.start), end: iso(l.end), colour: "", headsign: "" })) };
        showRequested();
        return true;
    }
    Component.onCompleted: {
        Share.accept("atlas.show", { types: ["geo"], label: () => L.t("atlas.map"), icon: "map", shows: true,
            receive: parcel => root.show(parcel.data, parcel.label) ? "" : null,
            answers: { "leave-by": (q, reply) => root.leaveBy(q, reply) } });
        Share.accept("atlas.route", { types: ["application/gpx+xml"], label: () => L.t("atlas.map"), icon: "map", shows: true,
            receive: parcel => root.showTrip(parcel.data, parcel.label) ? "" : null });
        Share.accept("atlas.scheme", { types: ["map-scheme"], label: () => L.t("atlas.map"), icon: "map",
            receive: parcel => root.schemeFrom(parcel) ? "" : null,
            withdraw: id => root.schemeBack(id) });
    }
    // ── the rules' "set": { "map-scheme": "dark" }: light or dark while the rule's time lasts, then back to
    // what it was. Kept in a ledger (id → { before, now }): the scheme is only kept while the bar runs,
    // so after a restart the rule's comes back from there ──
    readonly property var schemeLedger: Share.ledger("atlas-share.json")
    function schemeFrom(parcel) {
        if (!["auto", "light", "dark"].includes(parcel.data)) return false;
        const had = schemeLedger.find(parcel.id);
        let before = scheme;
        try { if (had) before = JSON.parse(had).before } catch (e) {}
        schemeLedger.remember(parcel.id, JSON.stringify({ before: before, now: parcel.data }));
        scheme = parcel.data;
        return true;
    }
    function schemeBack(id) {
        const had = schemeLedger.find(id);
        schemeLedger.forget(id);
        try { if (had) scheme = JSON.parse(had).before ?? "" } catch (e) {}
    }
    Connections {
        target: root.schemeLedger
        function onReadyChanged() {
            for (const id of Object.keys(root.schemeLedger.items))
                try { root.scheme = JSON.parse(root.schemeLedger.items[id]).now } catch (e) {}
        }
    }

    // the time and distance of a route, in words
    function duration(s) {
        const m = Math.round(s / 60);
        return m < 60 ? L.t("atlas.min", { minutes: m }) : L.t("atlas.h_min", { hours: Math.floor(m / 60), minutes: m % 60 });
    }
    function distance(m) { return m < 1000 ? L.t("atlas.m", { metres: Math.round(m / 10) * 10 }) : L.t("atlas.km", { km: (m / 1000).toFixed(m < 10000 ? 1 : 0) }) }

    IpcHandler {
        target: "atlas"
        function open(place: string): void { root.show(place, "") }     // a geo: link or a map link
        function toggle(): void { root.toggleRequested() }
        // the place chosen: "<name>\t<lat> <lon>", or "" (for scripts and tests)
        function place(): string { return root.place ? `${root.place.name ?? ""}\t${root.place.lat} ${root.place.lon}` : "" }
        // the map light or dark: "auto" (as the theme), "light", "dark", "" (the setting's) → the choice
        function scheme(want: string): string {
            if (!["", "auto", "light", "dark"].includes(want)) return `"${want}": auto, light or dark`;
            root.scheme = want;
            return want || "the setting's";
        }
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("atlas", () => L.t("atlas.the_map_as_you_left_it"), () => { root.forget() }) }

}
