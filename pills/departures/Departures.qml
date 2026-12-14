pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import qs.elements

// The departure board's data: departures, stops and trips from the pill's provider
// (scripts/departures.py, one module per provider in scripts/providers/).
// Your stop, main line and direction, walking time and recent destinations are saved in
// Quickshell's state dir (departures.json), so they survive restarts. A stop belongs to the
// provider it was found with: after switching provider, pick a stop again.
Singleton {
    id: root

    // ───────── settings ─────────
    // the pill's settings (DeparturesConfig.json)
    // its settings, read here (the same without the pill on the bar: config.json "services")
    readonly property var settings: Config.settingsOf("departures")
    readonly property string provider: settings.provider || "sl"
    // ── your home stop: the "stop" setting, { provider, id, tripId, name } (in your config; the ⌂ in
    // the card sets it, scripts/setup.py too; the pill's default is T-Centralen, SL). The board starts
    // there, and goes there again whenever the setting changes; a stop picked in the card holds until
    // then. A home stop of another provider is left for when that one's chosen. ──
    readonly property var stopSetting: settings.stop ?? ""
    readonly property var home: stopSetting && typeof stopSetting === "object" && stopSetting.id
                                && (stopSetting.provider || provider) === provider ? stopSetting : null
    readonly property bool atHome: hasStop && home !== null && String(home.id) === cfg.stopId
    onHomeChanged: applyStopSetting()
    property bool stateRead: false              // the saved state is in (it would undo the setting)
    function homeKey(h) { return JSON.stringify([provider, String(h.id), String(h.tripId ?? h.id), h.name ?? ""]) }
    function applyStopSetting() {
        if (!stateRead || !home) return;
        const key = homeKey(home);
        if (cfg.stopFromSetting === key) return;
        const first = cfg.stopFromSetting === "";
        cfg.stopFromSetting = key;
        // a board that had a stop before home stops existed keeps it: the home stop is only noted
        if (first && cfg.stopProvider === provider && cfg.stopId) return;
        setStop({ id: String(home.id), tripId: String(home.tripId ?? home.id), name: home.name ?? "" });
    }
    // the stop on the board becomes your home stop (written into your config)
    function setHome() {
        if (!hasStop) return;
        const h = { provider: provider, id: cfg.stopId, tripId: cfg.tripId, name: cfg.stopName };
        cfg.stopFromSetting = homeKey(h);           // already there: the board needn't start over
        Config.setPill("departures", { stop: h });
    }
    function goHome() { if (home) setStop({ id: String(home.id), tripId: String(home.tripId ?? home.id), name: home.name ?? "" }) }

    StateFile {
        id: file
        name: "departures.json"
        writeMissing: false     // an old sl.json is read over first (below)
        // save once, shortly after the last change: writing on every single property change
        // let a reload of the half-written file undo values set a moment later (e.g. picking a stop)
        saveDelay: 100
        onLoaded: if (!root.stateRead) { root.stateRead = true; root.applyStopSetting() }
        onLoadFailed: error => { if (error === FileViewError.FileNotFound) root.migrating = true; else { root.stateRead = true; root.applyStopSetting() } }
        JsonAdapter {
            id: cfg
            property string stopProvider: ""    // the provider the stop was found with
            property string stopId: ""          // its id for departures
            property string tripId: ""          // and for trips
            property string stopName: ""
            property string line: ""            // main line ("" = all lines)
            property int direction: 0           // its direction code (0 = both); the pill shows line + direction
            property int walk: 5                // minutes from home to the stop
            property var recent: []             // recent trip destinations [{ name, tripId }]
            property var reminders: []          // see "leave-now reminders" below
            property string stopFromSetting: "" // the "stop" setting last taken ([provider, id, tripId, name])
            property bool optionsHidden: false  // the board's lines, directions and walk time folded away
        }
    }
    // the SL pill's settings (sl.json, from before the rename) become these, once: read only when
    // departures.json isn't there yet
    property bool migrating: false
    FileView {
        id: oldFile
        path: root.migrating ? Quickshell.statePath("sl.json") : ""
        printErrors: false
        onLoaded: {
            try {
                const o = JSON.parse(text());
                cfg.stopProvider = "sl"; cfg.stopId = String(o.site ?? ""); cfg.tripId = o.globalId ?? "";
                cfg.stopName = o.stopName ?? ""; cfg.line = o.line ?? ""; cfg.direction = o.direction ?? 0;
                cfg.walk = o.walk ?? 5; cfg.reminders = o.reminders ?? [];
                cfg.recent = (o.recent ?? []).map(r => ({ name: r.name, tripId: r.globalId }));
            } catch (e) {}
            root.migrating = false;
            root.stateRead = true; root.applyStopSetting();
            file.writeAdapter();        // after: reading back what's written would undo a stop set later
        }
        onLoadFailed: { root.migrating = false; root.stateRead = true; root.applyStopSetting(); file.writeAdapter() }
    }
    // a stop of this provider (one found with another provider means nothing to this one)
    readonly property string stopId: cfg.stopProvider === provider ? cfg.stopId : ""
    readonly property bool hasStop: stopId !== ""
    // stop or provider changed (picked in the card, the setting, the saved settings loading) → start over
    onStopIdChanged: {
        departures = []; directions = []; stopDeviations = []; fetched = 0; error = "";
        Qt.callLater(refresh);      // once hasStop has caught up (it's a binding on stopId too)
    }
    readonly property string stopName: hasStop ? cfg.stopName : ""
    readonly property string tripId: hasStop ? cfg.tripId : ""
    // what the card credits, as the provider's terms ask: [{ text, url }]
    property var credits: []
    property string providerName: ({ sl: "SL", transitous: "Transitous" })[provider] ?? provider     // until the first answer names it
    // how often it may ask, in seconds (the provider's "refresh"): card open, next one soon, otherwise
    property var rates: ({ open: 30, near: 60, far: 180 })
    // the provider is off: its terms want a page to reach the app's makers, and elements/identity.json has none
    property bool needsContact: false
    function takeInfo(j) {
        if (j.credits) root.credits = j.credits;
        if (j.refresh && j.refresh.open) root.rates = j.refresh;
        if (j.providerName) root.providerName = j.providerName;
        root.needsContact = j.needsContact === true;
    }
    readonly property string line: cfg.line
    readonly property int direction: cfg.direction
    readonly property int walk: cfg.walk
    readonly property bool optionsHidden: cfg.optionsHidden
    function setOptionsHidden(on) { cfg.optionsHidden = on }
    readonly property var recent: hasStop ? (cfg.recent ?? []) : []

    function setDirection(code) { cfg.direction = code }
    function setLine(l) {
        cfg.line = l;
        if (l !== "") fetchIfOlder(lineAfter);
        // keep the direction only if this line goes that way
        // ("Alla" ignores the direction, so it's kept for when you go back to the line)
        if (l !== "" && cfg.direction !== 0 && !directionsFor(l).some(d => d.code === cfg.direction)) cfg.direction = 0;
    }
    // lines at this stop: tunnelbana, pendeltåg, tram, bus, boat — then by number
    readonly property var lines: {
        const order = { METRO: 0, TRAIN: 1, TRAM: 2, BUS: 3, SHIP: 4, FERRY: 4 };
        const seen = {};
        for (const d of departures) if (!seen[d.line]) seen[d.line] = { line: d.line, mode: d.mode, look: d.look, color: d.color, textColor: d.textColor };
        return Object.values(seen).sort((a, b) => ((order[a.mode] ?? 9) - (order[b.mode] ?? 9))
            || (parseInt(a.line) || 0) - (parseInt(b.line) || 0) || a.line.localeCompare(b.line));
    }
    // a line's directions, named the way that line names them ("Skarpnäck", "Hässelby strand")
    function directionsFor(l) {
        if (!l) return [];
        const seen = {};
        for (const d of departures) if (d.line === l && !seen[d.direction]) seen[d.direction] = { code: d.direction, name: d.directionName || d.destination };
        return Object.values(seen).sort((a, b) => a.code - b.code);
    }
    function setWalk(m) { cfg.walk = Math.max(0, Math.min(60, m)) }

    // ───────── a trip to a place another pill sends (Share: a geo: URI, the map's "Send to…") ─────────
    // The providers route to coordinates (departures.py: --to geo:…); the card opens on the trip.
    // Without a stop yet, the place waits until one is chosen.
    signal tripRequested()
    property var placeWaiting: null
    function tripToPlace(parcel) {
        const p = Share.place(parcel.data);
        if (!p) return null;
        const name = p.label || parcel.label || Language.t("departures.the_place");
        const o = Location.outward(p.lat, p.lon);      // (your home only to ~200 m with config "roundHome")
        const dest = { name: name, tripId: Share.geo(o.lat, o.lon, name).data };
        if (hasStop) planTrip(dest); else placeWaiting = dest;
        tripRequested();
        return "";
    }
    onHasStopChanged: if (hasStop && placeWaiting) { planTrip(placeWaiting); placeWaiting = null }
    // a journey as GPX (Share.gpx): its legs' lines, named and timed, for the map to show
    function tripParcel(j) {
        return Share.gpx({ name: Language.t("departures.trip_to", { trip_dest: tripDest?.name ?? "" }),
                           legs: j.legs.map(l => ({ walk: l.walk, line: l.line, mode: l.mode, from: l.from, to: l.to,
                                                    start: l.dep, end: l.arr, shape: l.shape ?? [] })) });
    }
    // (view: it opens the pill on the trip, so only while the pill is on a bar; leave-by answers either way)
    Component.onCompleted: Share.accept("departures.trip", { types: ["geo"], label: () => Language.t("departures.plan_a_trip"), icon: "tram", view: true,
        receive: parcel => root.tripToPlace(parcel),
        answers: { "leave-by": (q, reply) => root.leaveBy(q, reply) } })

    // "leave-by" (Share.ask; the calendar's leave in time), by public transport: the last trip from your
    // stop that's there by `arrive` (the provider's planner, arriving by), and when to leave for the stop
    // (your walk to it). Not while you look at another stop than your home stop: that isn't where you start.
    function leaveBy(q, reply) {
        const b = Share.place(q?.to);
        if (!hasStop || (home !== null && !atHome) || !b || !(q.arrive > Date.now()) || !(q.modes ?? []).includes("transit")) { reply(null); return }
        const o = Location.outward(b.lat, b.lon), to = Share.geo(o.lat, o.lon).data;
        const d = new Date(q.arrive);
        const when = `${d.getFullYear()}${Language.pad(d.getMonth() + 1)}${Language.pad(d.getDate())}${Language.pad(d.getHours())}${Language.pad(d.getMinutes())}`;
        const proc = leaveProc.createObject(root, { reply: reply, stop: stopName });
        proc.command = root.script("trip", "--from", cfg.tripId, "--to", to, "--when", when, "--mode", "arr");
        proc.running = true;
    }
    Component {
        id: leaveProc
        Process {
            property var reply
            property string stop
            stdout: StdioCollector { id: leaveOut }
            onExited: {
                let o = null;                   // (null: no answer; []: no trip there in time)
                try {
                    const d = JSON.parse(leaveOut.text);
                    const j = (d.journeys ?? []).find(x => x.best) ?? null;
                    o = !Array.isArray(d.journeys) ? null : !j ? [] : [{ mode: "transit", leave: root.leaveAt(j.dep), duration: Math.round((j.arr - root.leaveAt(j.dep)) / 1000),
                                  label: Language.t("departures.from", { stop: stop }) }];
                } catch (e) {}
                reply(o);
                destroy();
            }
        }
    }

    // keybind: qs -p ~/.config/quickshell/ostrobar ipc call departures toggle  (opens the card, keyboard ready)
    //         qs -p ~/.config/quickshell/ostrobar ipc call departures refresh (the board now, as ↻)
    signal toggleRequested()
    IpcHandler {
        target: "departures"
        function toggle(): void { root.toggleRequested() }
        function refresh(): void { root.refresh() }
    }

    // scripts/departures.py with this provider: ["python3", …, provider, cmd, args…]
    function script(...args) {
        return ["python3", "-I", Quickshell.shellPath("pills/departures/scripts/departures.py"), provider].concat(args);
    }
    // a new provider: its own stop (or none yet), fresh lists
    onProviderChanged: {
        results = []; journeys = []; tripDest = null; credits = []; needsContact = false; rates = { open: 30, near: 60, far: 180 };
        asks.search?.drop(); asks.trip?.drop(); searching = false; tripLoading = false;    // (the old provider's answers)
        infoProc.command = script("info"); infoProc.running = true;
    }
    // the provider's name, credits and refresh, and whether it's off, before any stop is chosen
    Process {
        id: infoProc
        stdout: StdioCollector {
            id: infoOut
            onStreamFinished: { try { const j = JSON.parse(infoOut.text); if (j.provider === root.provider) root.takeInfo(j) } catch (e) {} }
        }
    }

    // ───────── clock ─────────
    // every second while a departures pill is seen (its countdowns) or a reminder waits; else still:
    // nothing reads it then, and every binding on it ran each second (now again at once when seen)
    property real now: Date.now()
    Timer { interval: 1000; running: Seen.any("departures") || root.reminders.length > 0; repeat: true; triggeredOnStart: true
            onTriggered: { root.now = Date.now(); root.checkReminders() } }

    // like the boards: "Nu", "7 min", or the clock time when it's far off
    function countdown(ms) {
        const s = (ms - now) / 1000;
        if (s < 60) return Language.t("departures.now");
        const m = Math.floor(s / 60);
        return m >= 60 ? DateTime.time(ms) : Language.t("departures.min_short", { count: m });
    }
    function leaveAt(ms) { return ms - walk * 60000 }

    // ───────── departures ─────────
    property var departures: []
    property var directions: []
    property var stopDeviations: []
    property real fetched: 0
    property string error: ""
    // marked as old: the last fetch failed, or it's older than a board is kept (boardOld)
    readonly property bool stale: fetched > 0 && (error !== "" || now - fetched > boardOld * 60000 + 60000)
    property int watchers: 0                     // card open

    readonly property var mainDepartures: departures.filter(d => (cfg.line === "" || d.line === cfg.line)
        && (cfg.line === "" || cfg.direction === 0 || d.direction === cfg.direction) && d.expected > now - 30000)
    // next departure you can still make, given the walk
    readonly property var catchable: mainDepartures.find(d => !d.cancelled && d.expected - now >= walk * 60000 - 30000) ?? null

    property bool refreshPending: false
    function refresh() {
        if (!hasStop) return;
        if (depProc.running) { refreshPending = true; return }   // run again as soon as this one ends
        depProc.command = root.script("departures", "--stop", stopId);
        depProc.running = true;
        tried = Date.now();
    }
    Process {
        id: depProc
        onExited: if (root.refreshPending) { root.refreshPending = false; root.refresh() }
        stdout: StdioCollector {
            id: depOut
            onStreamFinished: {
                let j;
                try { j = JSON.parse(depOut.text) } catch (e) { root.error = "bad data"; return }
                if (j.provider !== root.provider) return;                  // a provider we've left
                root.takeInfo(j);
                if (!j.ok) { root.error = j.error || "error"; return }     // keep the last data, marked stale
                if (j.stop !== root.stopId) return;                        // a stop we've left
                root.error = "";
                root.departures = j.departures;
                root.directions = j.directions;
                root.stopDeviations = j.stopDeviations;
                root.fetched = j.fetched;
                root.span = Math.max(0, root.lastAt - j.fetched);
                // the provider's own name for the stop (keeps the title right whatever picked the stop)
                if (j.stopName && j.stopName !== cfg.stopName) cfg.stopName = j.stopName;
                root.syncReminders();
            }
        }
    }
    // ── when the board is fetched (each fetch is a call to the provider's service: only when it's
    // needed). The board holds the next hour or so, and the minutes left are counted here, so:
    //   - a pill seen (on a bar, not given way for room): when the board runs low (less than half of the time it covered is left, at most
    //     boardLow minutes: a provider sends so many departures, at a busy stop only 15 minutes'
    //     worth; at most every `far` seconds), or it's older than boardOld minutes; not while you're
    //     away (the session idle: locked, or no input for 5 min; a video playing isn't away)
    //   - the card opened: when the board is over openAfter seconds old; a line picked: lineAfter
    //   - a reminder set (on the board, or sent to the alarm or calendar): the provider's `near`
    //     rate until its leave time, away or not, so its delays reach the reminder
    //   - ↻ in the card: always
    // Kept for its services alone (config.json "services"): only what's asked ("leave-by"). ──
    readonly property real boardLow: Number(settings.boardLow ?? 30)       // minutes
    readonly property real boardOld: Number(settings.boardOld ?? 60)       // minutes
    readonly property real openAfter: Number(settings.openAfter ?? 120)    // seconds
    readonly property real lineAfter: Number(settings.lineAfter ?? 90)     // seconds
    IdleMonitor { id: idle; timeout: 300; respectInhibitors: true }
    readonly property bool away: idle.isIdle
    onAwayChanged: if (!away) fetchIfWanted()                          // back: a board that ran low or old meanwhile
    readonly property bool following: reminders.some(r => leaveAt(r.depart) > now)
    property real lowFetched: 0                                             // (a board that stays low isn't asked for again at once)
    readonly property real lastAt: departures.length ? Math.max(...departures.map(d => d.expected)) : 0   // the board's last departure
    property real span: 0                                                   // what the board covered when it came (ms)
    function age() { return fetched > 0 ? now - fetched : Infinity }
    function fetchIfOlder(seconds) { if (age() > seconds * 1000) refresh() }
    property real tried: 0                                                  // the last fetch asked for, answered or not
    function fetchIfWanted() {
        // (never more often than the provider's `near` rate; while its service doesn't answer, `far`)
        if (!hasStop || depProc.running || now - tried < 1000 * (error ? rates.far : rates.near)) return;
        if (following) { fetchIfOlder(rates.near); return }
        if (!Seen.any("departures") || away) return;
        if (fetched === 0 || age() > boardOld * 60000) { refresh(); return }
        if (lastAt - now < Math.min(boardLow * 60000, span / 2) && now - lowFetched > rates.far * 1000) { lowFetched = now; refresh() }
    }
    Timer { interval: 15000; running: true; repeat: true; triggeredOnStart: true; onTriggered: root.fetchIfWanted() }
    onCatchableChanged: if (fetched > 0 && !catchable) fetchIfWanted()     // the one shown has left: the board may have run dry

    // ───────── stop search (also used for trip destinations) ─────────
    property var results: []
    property bool searching: false
    property string pendingQuery: ""
    function search(q) { pendingQuery = q.trim(); searchDelay.restart() }
    Timer {
        id: searchDelay; interval: 350
        onTriggered: {
            if (root.pendingQuery.length < 2) { root.results = []; root.searching = false; root.asks.search?.drop(); return }
            root.searching = true;
            root.ask("search", root.script("search", "--query", root.pendingQuery), text => {
                root.searching = false;
                const j = JSON.parse(text);
                if (j.provider === root.provider) root.takeInfo(j);
                root.results = j.ok ? j.results : [];
            }, e => { root.searching = false; root.results = [] });
        }
    }
    // a question to the script where only the newest of its kind counts (a search, a trip): a newer
    // one stops the older, whose answer is dropped (elements/Ask.qml)
    property var asks: ({})
    function ask(kind, command, apply, failed) {
        Qt.createComponent(Quickshell.shellPath("elements/Ask.qml")).createObject(root, { owner: root, kind: kind, command: command, apply: apply, failed: failed });
    }
    function setStop(r) {
        if (!r.id) return;
        if (cfg.stopProvider !== provider) cfg.recent = [];    // another provider's destinations mean nothing here
        cfg.stopProvider = provider; cfg.stopId = r.id; cfg.stopName = r.name; cfg.tripId = r.tripId || r.id;
        cfg.line = ""; cfg.direction = 0;           // new stop: all lines
        journeys = []; tripFetched = 0; asks.trip?.drop(); tripLoading = false;   // (a trip from the old stop)
        if (tripDest) replanSoon.restart();          // same destination, from the new stop
    }

    // ───────── trips ─────────
    // when: "now", "dep" (leave at) or "arr" (arrive by) a time on today (0) or tomorrow (1)
    property string tripMode: "now"
    property int tripDay: 0
    property int tripMinutes: 8 * 60
    function setTripMode(m) {
        if (m !== "now" && tripMode === "now") {   // start from the next quarter hour
            const d = new Date(), q = Math.ceil((d.getHours() * 60 + d.getMinutes() + 1) / 15) * 15;
            tripDay = q >= 1440 ? 1 : 0;
            tripMinutes = q % 1440;
        }
        tripMode = m;
        replanSoon.restart();
    }
    function shiftTripTime(delta) {
        let t = tripMinutes + delta;
        if (t >= 1440 && tripDay === 0) { t -= 1440; tripDay = 1 }
        else if (t < 0 && tripDay === 1) { t += 1440; tripDay = 0 }
        tripMinutes = ((t % 1440) + 1440) % 1440;
        replanSoon.restart();
    }
    function setTripDay(d) { tripDay = d; replanSoon.restart() }
    readonly property real tripTarget: {
        const d = new Date(); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() + tripDay);
        return d.getTime() + tripMinutes * 60000;
    }
    function tripWhenArg() {
        const d = new Date(tripTarget);
        return `${d.getFullYear()}${Language.pad(d.getMonth() + 1)}${Language.pad(d.getDate())}${Language.pad(d.getHours())}${Language.pad(d.getMinutes())}`;
    }
    Timer { id: replanSoon; interval: 600; onTriggered: if (root.tripDest) root.planTrip(root.tripDest) }

    property var tripDest: null                  // { name, tripId }
    property var journeys: []
    property bool tripLoading: false
    property string tripError: ""
    property real tripFetched: 0
    function planTrip(dest) {
        const to = dest?.tripId || dest?.id;
        if (!to || !hasStop) return;
        tripDest = { name: dest.name, tripId: to };
        cfg.recent = [{ name: dest.name, tripId: to }]
            .concat((cfg.recent ?? []).filter(r => r.tripId !== to)).slice(0, 5);
        tripLoading = true; tripError = "";
        ask("trip", root.script("trip", "--from", tripId, "--to", to)
            .concat(tripMode === "now" ? [] : ["--when", tripWhenArg(), "--mode", tripMode]), text => root.tookTrip(text),
            e => { tripLoading = false; tripError = "bad data" });
    }
    function refreshTrip() { if (tripDest && !asks.trip && tripMode === "now" && now - tripFetched > 60000) planTrip(tripDest) }
    function tookTrip(text) {
        tripLoading = false;
        const j = JSON.parse(text);
        if (!j.ok) { tripError = j.error || "error"; return }
        journeys = j.journeys;
        tripFetched = Date.now();
        if (!j.journeys.length)
            tripError = j.mode === "arr" ? Language.t("departures.no_trip_arrives_in_time") : Language.t("departures.no_trips_found");
    }

    // ───────── leave-now reminders ─────────
    // { key, depart (ms), label, type: "notify" | "sent", uid, receipts }
    //   notify: a notification at depart − walk (follows delays)
    //   sent  : the trip as an event (Share: text/calendar, from the leave time to the departure, a
    //           reminder at its start) handed to whoever takes events: the clock (an alarm), the
    //           calendar (a synced one: the phone reminds you even when the computer is off) … The
    //           bar says who (Share.targets). Sent with the departure's key (line, destination,
    //           timetabled time: not its delay), so sending again moves what's there instead of
    //           making another; the receipts let it be taken back from all of them at once.
    readonly property var reminders: cfg.reminders ?? []
    function depKey(d) { return d.line + "|" + d.destination + "|" + d.scheduled }
    // a sent reminder is gone once every receiver says what it took is done or gone (an alarm rung or
    // deleted in the clock); one that can't say (undefined) keeps it until the departure
    function over(x) { const s = Share.state(x); return s === "done" || s === "gone" }
    function sentGone(r) { return r.receipts.length > 0 && r.receipts.every(over) }
    function reminderFor(key) {
        const r = reminders.find(x => x.key === key);
        return !r || (r.type === "sent" && sentGone(r)) ? null : r;
    }
    function removeReminder(key) {
        const r = reminders.find(x => x.key === key);
        if (r && r.type === "sent") for (const x of r.receipts) if (Share.state(x) !== "gone") Share.withdraw(x, "departures");
        cfg.reminders = reminders.filter(x => x.key !== key);
    }
    function addReminder(key, depart, label) {
        cfg.reminders = reminders.filter(x => x.key !== key).concat([{ key: key, depart: depart, label: label, type: "notify" }]);
    }
    // the event a reminder sends: its UID stays the same for the same departure, so sending it to
    // another receiver is the same event there too
    function reminderEvent(key, depart, label) {
        const r = reminders.find(x => x.key === key && x.type === "sent");
        const uid = r ? r.uid : "ostrobar-departure-" + Date.now().toString(36) + Math.floor(Math.random() * 1e6).toString(36);
        return Object.assign(Share.event({ uid: uid, title: "\u{1f686} " + label + " " + DateTime.time(depart), start: leaveAt(depart), end: depart, alarm: 0 }),
                             { from: "departures", key: key });
    }
    // a receipt from Share (SendTo's sent): kept on the departure's reminder (a notify one becomes sent)
    function addSent(key, depart, label, parcel, receipt) {
        if (!receipt?.ok) return;
        const ev = Share.readEvent(parcel.data);
        const r = reminders.find(x => x.key === key && x.type === "sent");
        const receipts = (r ? r.receipts : []).filter(x => x.to !== receipt.to).concat([{ to: receipt.to, id: receipt.id, info: receipt.info }]);
        cfg.reminders = reminders.filter(x => x.key !== key)
            .concat([{ key: key, depart: depart, label: label, type: "sent", uid: ev ? ev.uid : "", receipts: receipts }]);
    }
    // the icon of the first receiver it went to ("": that one's gone)
    function sentIcon(r) { Share.changes; return r.receipts.length ? Share.receivers[r.receipts[0].to]?.icon ?? "" : "" }
    // older reminders, once: receipts { owner, id } (before the ids: the id is the receiver's own, which
    // it still knows); an alarm set before Share (type "alarm"): let go (its departure is long gone; the
    // alarm stays in the clock)
    onStateReadChanged: if (stateRead && reminders.some(r => r.type === "alarm" || (r.receipts ?? []).some(x => x.owner)))
        cfg.reminders = reminders.filter(r => r.type !== "alarm")
            .map(r => r.receipts ? Object.assign({}, r, { receipts: r.receipts.map(x => x.owner ? { to: x.owner, id: String(x.id) } : x) }) : r);

    // a departure's expected time moved (delay) → move its notification along
    function syncReminders() {
        cfg.reminders = reminders.map(r => {
            if (r.type !== "notify") return r;
            const d = departures.find(x => depKey(x) === r.key);
            return d ? Object.assign({}, r, { depart: d.expected }) : r;
        });
    }
    function pruneReminders() {
        // a sent one while a receiver still has it ("done"/"gone" only from a receiver that's there
        // and says so: one that hasn't started yet can't throw it away), else until an hour after
        const keep = reminders.filter(r => r.type === "sent" ? !sentGone(r) && (r.depart > now - 3600000 || r.receipts.some(x => Share.state(x) === "active"))
                                                             : r.depart > now - 3600000);
        if (keep.length !== reminders.length) cfg.reminders = keep;
    }
    Timer { interval: 60000; running: true; repeat: true; triggeredOnStart: true; onTriggered: root.pruneReminders() }
    function checkReminders() {
        const due = reminders.filter(r => r.type === "notify" && now >= leaveAt(r.depart));
        if (!due.length) return;
        cfg.reminders = reminders.filter(r => !due.includes(r));
        for (const r of due) {
            const left = Math.round((r.depart - now) / 60000);
            Quickshell.execDetached(["notify-send", "-u", "critical", "-a", "ostrobar", "-i", "mark-location-symbolic",
                                     Language.t("departures.time_to_go"), Language.t("departures.leaves", { label: r.label, time: DateTime.time(r.depart, settings.dateTime) }) + (left > 0 ? " " + Language.t("departures.in_min", { left: left }) : "")]);
        }
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("departures", () => Language.t("departures.the_trips_you_planned_last"), () => { cfg.recent = [] }) }

}
