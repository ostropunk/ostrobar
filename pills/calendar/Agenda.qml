pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// Calendar maths + agenda data (scripts/agenda.py → khal, synced from Google by vdirsyncer).
// Weeks: the first day and week numbers are config.json's "dateTime" (elements/DateTime.qml).
Singleton {
    id: root

    signal toggleRequested(int what)    // 1 peek (the month), 2 open (calendar and agenda)

    // qs -p ~/.config/quickshell/ostrobar ipc call calendar open|peek
    IpcHandler {
        target: "calendar"
        function open(): void { root.toggleRequested(2) }
        function peek(): void { root.toggleRequested(1) }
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
    function key(d) { return `${d.getFullYear()}-${Language.pad(d.getMonth() + 1)}-${Language.pad(d.getDate())}` }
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
    // ---------- for other pills: Share (elements/Share.qml) ----------
    // An event (text/calendar) goes into the calendar pill's defaultCalendar ("": the first one you can
    // write to), under its own UID; queued, and quiet: nothing shows in the calendar's own form. The ids
    // it came with are kept (calendar-share.json): the same id again replaces that event, withdrawing it
    // deletes it, and state() says "done" once it's over.
    readonly property string defaultCalendar: Config.settingsOf("calendar").defaultCalendar ?? ""    // (read here: the same without the pill)
    readonly property var ledger: Share.ledger("calendar-share.json")
    Component.onCompleted: {
        Share.accept("calendar.add", { types: ["text/calendar"], label: () => Language.t("calendar.calendar"), icon: "calendar",
            receive: p => root.receiveEvent(p), state: id => root.shareState(id), withdraw: id => root.shareWithdraw(id),
            answers: { "events": (q, reply) => root.eventsBetween(q, reply) } });
    }
    // ── Share's "events" question (the automations: { "event": "meeting" }): the events between q.from and q.to
    // (ms), read with agenda.py on its own, so the views' loaded range stays as it is ──
    // A run reads whole days; each question is answered only by a run that read all of its days. One
    // asked while a run reads other days waits for the next run (made for all that wait).
    property var eventAsks: []          // [{ from, to, reply }] not answered yet
    property var askRead: null          // { from, to } (ms): the days the running run reads
    function eventsBetween(q, reply) {
        const from = Number(q?.from), to = Number(q?.to);
        if (!(from > 0 && to > from) || to - from > 31 * 86400000) { reply(null); return }
        eventAsks = eventAsks.concat([{ from: from, to: to, reply: reply }]);
        nextAsk();
    }
    // the days to read for these questions: all of theirs, or the first one's when that's over 31 days
    function askDays(asks) {
        const day = t => { const d = new Date(t); return new Date(d.getFullYear(), d.getMonth(), d.getDate()) };
        let from = Math.min(...asks.map(a => a.from)), to = Math.max(...asks.map(a => a.to));
        if (to - from > 31 * 86400000) { from = asks[0].from; to = asks[0].to }
        return { from: day(from).getTime(), to: addDays(day(to), 1).getTime(),     // (--to's day is read too)
                 fromKey: key(day(from)), toKey: key(day(to)) };
    }
    // a run's answer: { answered: the questions it read all the days of, waiting: the others }
    function askSplit(asks, read) {
        const inside = a => a.from >= read.from && a.to <= read.to;
        return { answered: asks.filter(inside), waiting: asks.filter(a => !inside(a)) };
    }
    function nextAsk() {
        if (askProc.running || !eventAsks.length) return;
        const d = askDays(eventAsks);
        askRead = { from: d.from, to: d.to };
        askProc.command = ["python3", "-I", Quickshell.shellPath("pills/calendar/scripts/agenda.py"),
                           "--from", d.fromKey, "--to", d.toKey];
        askProc.running = true;
    }
    function ms(date, time) {          // "YYYY-MM-DD", "HH:MM" (or "") → ms, local time
        const [y, m, dd] = date.split("-").map(Number);
        const [h, mi] = (time || "0:0").split(":").map(Number);
        return new Date(y, m - 1, dd, h, mi).getTime();
    }
    Process {
        id: askProc
        stdout: StdioCollector {
            onStreamFinished: {
                let list = null;
                try {
                    const j = JSON.parse(text);
                    if (j.status === "ok")
                        list = j.events.map(e => ({ title: e.title || Language.t("calendar.no_title"), calendar: e.cal, allDay: e.allDay,
                            start: root.ms(e.startDate, e.startTime),
                            end: e.allDay ? root.ms(e.endDate, "") + 86400000 : root.ms(e.endDate, e.endTime) }));
                } catch (e) { console.warn(`calendar: events for Share: ${e}`) }
                root.answerAsks(list);
            }
        }
        // the next run for those still waiting (and none for this one's if it printed nothing)
        onExited: { root.answerAsks(null); Qt.callLater(root.nextAsk) }
    }
    function answerAsks(list) {
        if (!askRead) return;              // (answered already)
        const split = askSplit(eventAsks, askRead);
        eventAsks = split.waiting;
        askRead = null;
        for (const a of split.answered) a.reply(list ? list.filter(e => e.end > a.from && e.start < a.to) : null);
    }
    // the ledger keeps "uid|end (ms)"; receipts from before the ids: the id is the uid itself
    function sharedUid(id) { return (ledger.find(id) || id).split("|")[0] }
    function shareState(id) {
        const v = ledger.find(id);
        if (!ledger.ready || !v) return undefined;
        return +v.split("|")[1] < Date.now() ? "done" : "active";
    }
    function shareWithdraw(id) { queueDelete(sharedUid(id)); ledger.forget(id) }
    function receiveEvent(p) {
        const e = Share.readEvent(p.data);
        if (!e) return null;
        // sent again: the old one goes first (its uid may be another)
        const before = ledger.find(p.id);
        if (before) queueDelete(before.split("|")[0]);
        ledger.remember(p.id, e.uid + "|" + e.end);
        const s = new Date(e.start), en = new Date(e.end);
        queueEvent({ calendar: defaultCalendar, uid: e.uid, title: e.title || Language.t("calendar.no_title"), date: s, location: e.location,
                     start: e.allDay ? "" : Language.hhmm(e.start), end: e.allDay ? "" : Language.hhmm(e.end > e.start ? e.end : e.start),
                     alarm: e.alarm === null ? undefined : Math.max(0, e.alarm) },
                   null, err => Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "x-office-calendar",
                                                         Language.t("calendar.not_added_to_the_calendar"), Share.plain(e.title + ": " + err)]));
        return Language.t("calendar.in_the_calendar");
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
        const near = Location.outward(Location.lat, Location.lon);     // (your home only to ~200 m with "roundHome")
        placeProc.command = ["python3", "-I", Quickshell.shellPath("elements/scripts/places.py"), "search", "--q", t,
                             "--near", near.lat + "," + near.lon, "--lang", Language.lang];
        placeProc.running = true;
    }
    function setPlace(t, v) {
        const o = Object.assign({}, places);
        delete o[t];
        o[t] = v;
        const old = Object.keys(o);
        if (old.length > 100) delete o[old[0]];         // (the newest hundred)
        places = o;
    }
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
        stderr: SplitParser { onRead: line => console.warn(line) }     // (a failed sync: calendars.py)
        stdout: StdioCollector {
            id: eventOut
            onStreamFinished: {
                let j;
                try { j = JSON.parse(eventOut.text) } catch (e) { j = { ok: false, error: Language.t("calendar.couldn_t_save_the_event") } }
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
        stderr: SplitParser { onRead: line => console.warn(line) }     // (a failed sync: calendars.py)
        stdout: StdioCollector {
            id: delOut
            onStreamFinished: {
                root.deleting = false;
                let r;
                try { r = JSON.parse(delOut.text) } catch (e) { r = { ok: false, error: Language.t("calendar.couldn_t_delete_the_event") } }
                root.loadedRange = "";
                if (r.ok) root.eventDeleted(); else root.deleteError = r.error;
            }
        }
    }

    Process {
        id: addProc
        stderr: SplitParser { onRead: line => console.warn(line) }     // (a failed sync: calendars.py)
        stdout: StdioCollector {
            id: addOut
            onStreamFinished: {
                root.adding = false;
                let r;
                try { r = JSON.parse(addOut.text) } catch (e) { r = { ok: false, error: Language.t("calendar.couldn_t_save_the_event") } }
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
                    for (const e of j.events) {
                        e.color = root.colorMap[e.color] ?? root.nearest(e.color);
                        e.title = e.title || Language.t("calendar.no_title");      // (agenda.py: "" for none)
                    }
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
    QtObject { Component.onCompleted: Privacy.keeps("calendar", () => Language.t("calendar.the_events_places_found_while_the"), () => { root.places = {} }) }

}
