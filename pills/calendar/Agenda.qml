pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// Calendar maths + agenda data (scripts/agenda.py → khal, synced from Google by vdirsyncer).
// Weeks: the first day and week numbers are config.json's "dateTime" (elements/DateTime.qml).
Singleton {
    id: root

    property int watchers: 0            // calendar views currently open
    signal openRequested(int what)      // 1 peek (the month), 2 open (calendar and agenda)

    // qs -p ~/.config/quickshell/ostrobar ipc call calendar open|peek
    IpcHandler {
        target: "calendar"
        function open(): void { root.openRequested(2) }
        function peek(): void { root.openRequested(1) }
    }
    property string status: "loading"  // ok | nokhal | loading | error
    property var events: []
    property var byDay: ({})
    property var errors: []
    property var calendars: []          // [{ name, color (Everforest), readOnly }]
    readonly property var writableCalendars: calendars.filter(c => !c.readOnly)
    property string loadedRange: ""
    property real loadedAt: 0

    // ---------- date helpers ----------
    function key(d) { return `${d.getFullYear()}-${L.pad(d.getMonth() + 1)}-${L.pad(d.getDate())}` }
    function addDays(d, n) { return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n) }
    function sameDay(a, b) { return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate() }

    // Google's calendar colours → Everforest accents. Every calendar gets its own accent,
    // chosen so the total hue shift is smallest (purple stays purple, orange stays orange …).
    readonly property var accents: [Theme.red, Theme.orange, Theme.yellow, Theme.green, Theme.aqua, Theme.blue, Theme.purple]
    property var colorMap: ({})
    property string calendarsSig: ""
    function hueDist(a, b) { const d = Math.abs(Qt.color(a).hsvHue - b.hsvHue); return Math.min(d, 1 - d) }
    function nearest(c) {
        let best = accents[0];
        for (const a of accents) if (hueDist(c, a) < hueDist(c, best)) best = a;
        return best;
    }
    function buildColorMap(cals) {
        const srcs = [...new Set(cals.map(c => c.color))];
        const map = {};
        if (srcs.length > accents.length) {          // more calendars than accents: plain nearest
            for (const c of srcs) map[c] = nearest(c);
            return map;
        }
        // try every one-to-one assignment (≤ 7 calendars → at most 5040) and keep the best
        let bestCost = Infinity, bestPick = [];
        const used = new Array(accents.length).fill(false), pick = [];
        function go(i, cost) {
            if (cost >= bestCost) return;
            if (i === srcs.length) { bestCost = cost; bestPick = pick.slice(); return }
            for (let k = 0; k < accents.length; k++) {
                if (used[k]) continue;
                used[k] = true; pick.push(k);
                go(i + 1, cost + hueDist(srcs[i], accents[k]));
                used[k] = false; pick.pop();
            }
        }
        go(0, 0);
        srcs.forEach((c, i) => map[c] = accents[bestPick[i]]);
        return map;
    }

    // filter: while new data loads, events and byDay update one after the other and
    // the indices can briefly point past the end
    function eventsOn(d) { return (byDay[key(d)] ?? []).map(i => events[i]).filter(e => e) }

    // ---------- loading ----------
    property var pending: null
    function ensure(from, to, force) {
        const range = key(from) + "_" + key(to);
        if (!force && range === loadedRange && Date.now() - loadedAt < 15 * 60000) return;
        pending = { from: key(from), to: key(to), range: range, force: !!force };
        if (!proc.running) startPending();
    }
    function startPending() {
        if (!pending) return;
        const p = pending; pending = null;
        proc.range = p.range;
        proc.command = ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/agenda.py"), "--from", p.from, "--to", p.to];
        proc.running = true;
    }
    // ---------- adding events ----------
    property bool adding: false
    property string addError: ""
    signal eventAdded()
    // { calendar, title, date: Date, allDay, start: "HH:MM", end: "HH:MM", location }; with `uid`: that
    // event changed in place (editevent.py; its calendar stays)
    function addEvent(ev) {
        const cmd = ev.uid
            ? ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/editevent.py"),
               "--uid", ev.uid, "--title", ev.title, "--date", key(ev.date), "--location", ev.location ?? ""]
            : ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/addevent.py"),
               "--calendar", ev.calendar, "--title", ev.title, "--date", key(ev.date)];
        if (!ev.allDay) cmd.push("--start", ev.start, "--end", ev.end);
        if (ev.location && !ev.uid) cmd.push("--location", ev.location);
        addError = "";
        adding = true;
        addProc.command = cmd;
        addProc.running = true;
    }
    // ---------- hooks for other pills (elements/Hooks.qml): events made and deleted from elsewhere ----------
    // (SL's reminders). Queued, and quiet: nothing shows in the calendar's own form.
    // Share (elements/Share.qml): an event (text/calendar) goes into the calendar pill's
    // defaultCalendar ("": the first one you can write to), under its own UID: that's the receipt, and
    // withdrawing it deletes the event
    property string defaultCalendar: ""
    Component.onCompleted: {
        Hooks.provide("calendar.addEvent", (ev, done) => root.queueEvent(ev, done));
        Hooks.provide("calendar.deleteEvent", uid => root.deleteEvent(uid));
        Share.accept("calendar.add", { types: ["text/calendar"], label: () => L.t("Calendar"), icon: "calendar",
            receive: p => root.receiveEvent(p), withdraw: uid => root.queueDelete(uid) });
    }
    function receiveEvent(p) {
        const e = Share.readEvent(p.data);
        if (!e) return null;
        const s = new Date(e.start), en = new Date(e.end);
        queueEvent({ calendar: defaultCalendar, uid: e.uid, title: e.title || L.t("(no title)"), date: s, location: e.location,
                     start: e.allDay ? "" : L.hhmm(e.start), end: e.allDay ? "" : L.hhmm(e.end > e.start ? e.end : e.start),
                     alarm: e.alarm === null ? undefined : Math.max(0, e.alarm) },
                   null, err => Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "x-office-calendar",
                                                         L.t("Not added to the calendar"), Share.plain(e.title + ": " + err)]));
        return e.uid;
    }
    // ───── an event's place: its location text as a place on the map (elements/scripts/places.py,
    // searched near the bar's location), asked only when an event is opened, a day's cache there ─────
    // places: location text → { lat, lon, name } (found), false (not found), "…" (asking)
    property var places: ({})
    function placeOf(text) {
        const t = String(text ?? "").trim();
        if (!t) return null;
        const p = places[t];
        return p === undefined || p === "…" ? null : p;
    }
    function findPlace(text) {
        const t = String(text ?? "").trim().slice(0, 200);
        if (!t || places[t] !== undefined) return;
        const own = Share.place(t);                     // a geo: or map link is a place already
        if (own) { setPlace(t, { lat: own.lat, lon: own.lon, name: own.label || t }); return }
        if (placeProc.running) { placeProc.waiting = t; return }
        setPlace(t, "…");
        placeProc.text = t;
        placeProc.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/places.py"), "search", "--q", t,
                             "--near", Location.lat + "," + Location.lon, "--lang", L.lang];
        placeProc.running = true;
    }
    function setPlace(t, v) { const o = Object.assign({}, places); o[t] = v; places = o }
    Process {
        id: placeProc
        property string text: ""
        property string waiting: ""
        stdout: StdioCollector { onStreamFinished: {
            let found = undefined;                      // (no answer: asked again next time it's opened)
            try {
                const d = JSON.parse(text);
                if (d.ok) found = d.places.length ? { lat: d.places[0].lat, lon: d.places[0].lon, name: placeProc.text } : false;
            } catch (e) {}
            root.setPlace(placeProc.text, found);
        } }
        onExited: if (waiting) { const w = waiting; waiting = ""; Qt.callLater(() => root.findPlace(w)) }
    }

    // a place as a service is told it: your home only to ~200 m with config "roundHome" (Location.outward)
    function out(p) { const o = Location.outward(p.lat, p.lon); return o.lat + "," + o.lon }
    // ───── leave in time: from your home (Location.home) to an event's place, there by its start
    // (elements/scripts/routes.py; asked when such an event is opened, remembered while the bar runs) ─────
    // trips: key → { leave (ms), duration (s), mode } (found), false (no way there in time), "…" (asking)
    property var trips: ({})
    function tripKey(place, start, mode) {
        const h = Location.home;
        return h && place ? [h.lat, h.lon, place.lat, place.lon, start, mode].join("|") : "";
    }
    function tripOf(place, start, mode) { const t = trips[tripKey(place, start, mode)]; return t === undefined || t === "…" ? null : t }
    function findTrip(place, start, mode) {
        const k = tripKey(place, start, mode), h = Location.home;
        if (!k || trips[k] !== undefined || start <= Date.now()) return;
        if (tripProc.running) { tripProc.waiting = [place, start, mode]; return }
        setTrip(k, "…");
        tripProc.key = k;
        tripProc.mode = mode;
        tripProc.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/routes.py"), "route",
                            "--from", out(h), "--to", out(place), "--mode", mode,
                            "--arrive", new Date(start).toISOString(), "--lang", L.lang];
        tripProc.running = true;
    }
    function setTrip(k, v) { const o = Object.assign({}, trips); o[k] = v; trips = o }
    Process {
        id: tripProc
        property string key: ""
        property string mode: ""
        property var waiting: null
        stdout: StdioCollector { onStreamFinished: {
            let found = undefined;                      // (no answer: asked again next time it's opened)
            try {
                const d = JSON.parse(text);
                if (d.ok) found = d.route.shape.length && d.route.start
                    ? { leave: Date.parse(d.route.start), duration: d.route.duration, mode: tripProc.mode } : false;
            } catch (e) {}
            root.setTrip(tripProc.key, found);
        } }
        onExited: if (waiting) { const w = waiting; waiting = null; Qt.callLater(() => root.findTrip(...w)) }
    }

    property var eventQueue: []
    // { calendar ("": the first writable), title, date: Date, start?, end?: "HH:MM", alarm?: minutes,
    //   uid?, location? }; done(uid) once it's saved, failed(error) when it isn't
    function queueEvent(ev, done, failed) {
        const cmd = ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/addevent.py"),
                     "--calendar", ev.calendar ?? "", "--title", ev.title, "--date", key(ev.date)];
        if (ev.start) cmd.push("--start", ev.start, "--end", ev.end);
        if (ev.alarm !== undefined) cmd.push("--alarm", String(ev.alarm));
        if (ev.uid) cmd.push("--uid", ev.uid);
        if (ev.location) cmd.push("--location", ev.location);
        eventQueue = eventQueue.concat([{ cmd: cmd, done: done, failed: failed }]);
        nextEvent();
    }
    // a quiet delete, after what's queued before it (a shared event withdrawn)
    function queueDelete(uid) {
        eventQueue = eventQueue.concat([{ cmd: ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/delevent.py"), "--uid", uid] }]);
        nextEvent();
    }
    function nextEvent() {
        if (eventProc.running || !eventQueue.length) return;
        eventProc.job = eventQueue[0];
        eventQueue = eventQueue.slice(1);
        eventProc.command = eventProc.job.cmd;
        eventProc.running = true;
    }
    Process {
        id: eventProc
        property var job
        stdout: StdioCollector {
            id: eventOut
            onStreamFinished: {
                let j;
                try { j = JSON.parse(eventOut.text) } catch (e) { j = { ok: false, error: L.t("couldn't save the event") } }
                if (j.ok) { if (j.uid) eventProc.job.done?.(j.uid); root.loadedRange = "" }
                else eventProc.job.failed?.(j.error ?? "");
            }
        }
        onExited: root.nextEvent()
    }
    // deleting (delevent.py syncs before and after: seconds); reloaded once it's done
    property bool deleting: false
    property string deleteError: ""
    signal eventDeleted()
    function deleteEvent(uid) {
        if (delProc.running) return;
        deleteError = "";
        deleting = true;
        delProc.command = ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/delevent.py"), "--uid", uid];
        delProc.running = true;
    }
    Process {
        id: delProc
        stdout: StdioCollector {
            id: delOut
            onStreamFinished: {
                root.deleting = false;
                let r;
                try { r = JSON.parse(delOut.text) } catch (e) { r = { ok: false, error: L.t("couldn't delete the event") } }
                root.loadedRange = "";
                if (r.ok) root.eventDeleted(); else root.deleteError = r.error;
            }
        }
    }

    Process {
        id: addProc
        stdout: StdioCollector {
            id: addOut
            onStreamFinished: {
                root.adding = false;
                let r;
                try { r = JSON.parse(addOut.text) } catch (e) { r = { ok: false, error: L.t("couldn't save the event") } }
                if (r.ok) {
                    root.loadedRange = "";            // force a reload so it shows up right away
                    root.eventAdded();
                } else root.addError = r.error;
            }
        }
    }

    Process {
        id: proc
        property string range
        stdout: StdioCollector {
            id: out
            onStreamFinished: {
                try {
                    const j = JSON.parse(out.text);
                    root.status = j.status;
                    const sig = JSON.stringify(j.calendars);
                    if (sig !== root.calendarsSig) { root.colorMap = root.buildColorMap(j.calendars); root.calendarsSig = sig }
                    for (const e of j.events) e.color = root.colorMap[e.color] ?? root.nearest(e.color);
                    root.calendars = j.calendars.map(c => ({ name: c.name, readOnly: c.readOnly,
                                                             color: root.colorMap[c.color] ?? root.nearest(c.color) }));
                    root.events = j.events;
                    root.byDay = j.byDay;
                    root.errors = j.errors;
                    root.loadedRange = proc.range;
                    root.loadedAt = Date.now();
                } catch (e) { root.status = "error" }
            }
        }
        onExited: root.startPending()
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("calendar", () => L.t("the events' places, and the ways there, found while the bar runs"), () => { root.places = {}; root.trips = {} }) }

}
