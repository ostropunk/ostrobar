pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Share: how pills hand things to each other, and ask each other, without knowing each other. A pill
// that can take something, or answer something, says so once; a pill that has something asks who
// takes it (elements/SendTo.qml shows them as a "Send to…" row) and sends it there. The bar routes it
// and never reads it: the sender packs it, the receiver checks and unpacks it. A pill never names
// another pill's receiver in its code (tests/share_test.js): who gets what is the person's choice.
//
// A parcel: { type, data, label, from, key }
//   type   a standard format: "geo" (a place: a geo: URI, RFC 5870: "geo:59.3293,18.0686?q=Stockholm"),
//          "text/plain", "text/uri-list" (one link a line), "text/calendar" (an event: Share.event /
//          readEvent), "application/gpx+xml" (a trip or route: Share.gpx / readGpx), "notification"
//          (something to tell you elsewhere, like on the phone: its text), "do-not-disturb" ("on" or
//          "off": the automations), and what an automation's "set" sets ("settable": sent when its time starts,
//          withdrawn when it ends): "brightness" ("40"), "map-scheme" ("auto", "light", "dark"). Keep this list (and
//          docs/reference/framework.md, "Share") up to date: tests/share_test.js holds pills to it.
//   data   the thing itself, as text in that format
//   label  what a person calls it ("Stockholm Central"), for the chooser and notifications
//   from   the sending pill's name ("departures")
//   key    what the thing is to the sender, made of what doesn't change about it (an event's uid, a
//          trip and its stop: not its time, which may move). The same key again is the same thing:
//          the receiver updates what it made instead of making another. No key: a new thing each time.
// Share makes the parcel's id out of them: from + ":" + a hash of the key ("departures:k3x9…"); the
// receiver sees parcel.id, the sender can make it again any time (Share.idOf) and needn't keep it.
//
// Receive (usually in a backend's Component.onCompleted):
//   Share.accept("clock.alarm", { types: ["text/calendar"], label: () => Language.t("bar.alarm"), icon: "alarmClock",
//                receive: parcel => …, state: id => …, withdraw: id => …, answers: { … }, shows: false })
//     receive  takes it: gives back what the sender may want to know ("" or a text: the receipt's info,
//              "Alarm 07:40"), or null when it can't take this one (it says why itself)
//     state    (optional) what became of it, by parcel.id: "active", "done" (rung, used, past) or "gone"
//              (deleted); undefined: can't say. Share.ledger() keeps a receiver's ids → its own things.
//     withdraw (optional) take it back, by parcel.id
//     answers  (optional) questions it answers: { "leave-by": (question, reply) => … } (ask, below)
//     shows    (optional) it only shows the parcel (the map): something from outside may go there
//              without asking
//   (Share.changed() when what its state() answers may have changed: bindings follow)
// Send:
//   Share.targets("geo", except, from)         → [{ id, label, icon }] who takes it (with `from`, the pill
//                                                asking: where it sent that last first; built-in last)
//   const r = Share.send(parcel, "phone.send") → a receipt { to, id, ok, info } (null: no such receiver)
//   Share.state(r) → "active" / "done" / "gone" / undefined (can't say: never read it as "gone")
//   Share.withdraw(r, "departures")            (only the sender's own: its id starts with its name)
// Ask (a question any pill may answer; answers come as they come, kept 15 min, late ones dropped):
//   const q = Share.ask("leave-by", { to: Share.geo(…).data, arrive: ms, from: Share.geo(…).data, modes: ["walk"] })
//   Share.answers(q) → [{ by, label, icon, answer }], a binding: it grows as answers come in
//   Share.waiting(q) → true while someone is still answering
//   a pill that answers: answers: { "leave-by": (question, reply) => { …; reply(answer) } } (reply(null):
//   no answer from it). The questions there are (keep docs/reference/framework.md in step):
//     "leave-by"  { to: a geo: URI, arrive: ms, from: a geo: URI (home), modes: ["transit", "walk", "bike", "car"] }
//                 → [{ mode, leave: ms, duration: s, label }]: when to leave to be there in time ([]: no
//                 way there in time; null: not one it answers)
//     "weather"   {} → { condition: "clear" … "thunder" (the automations' words), temp: °C, place, hours: [{ at: ms,
//                 condition }], days: [{ date: "YYYY-MM-DD", condition, min, max }] }: the weather now, and
//                 the forecast for the next hours and days
//     "events"    { from: ms, to: ms } → [{ title, calendar, start: ms, end: ms, allDay }]: the events in
//                 that time (an all-day one from its first midnight to the one after its last day)
// The bar's own parts (elements/Automations.qml) use pills the same way: they ask, and send to whoever takes a
// type ("do-not-disturb"), never naming a pill. A pill's backend may run without the pill on the bar
// (config.json "services", elements/Services.qml), so what it accepts here holds either way.
// From outside:  qs -p ~/.config/quickshell/ostrobar ipc call share send geo "geo:59.33,18.07" "Stockholm"
//   (or `ostrobar share send …`): shown, never acted on by itself (Share.incoming); its id "outside:…"
Singleton {
    id: root

    // the formats and questions there are, each with how it's made and read (Share.catalog() shows them;
    // a new one goes here, with its line in docs/reference/framework.md)
    readonly property var formats: ({
        "geo":                 { what: "a place", data: "a geo: URI (RFC 5870): geo:59.3293,18.0686?q=Riksdagen",
                                 make: "Share.geo(lat, lon, name)", read: "Share.place(text) → { lat, lon, label }" },
        "text/plain":          { what: "text", data: "the text", make: "{ type: \"text/plain\", data: text, label }", read: "the data" },
        "text/uri-list":       { what: "links", data: "one link a line", make: "{ type: \"text/uri-list\", data: links.join(\"\\n\"), label }", read: "the data, split on lines" },
        "text/calendar":       { what: "an event", data: "iCalendar (RFC 5545), one VEVENT, an optional VALARM",
                                 make: "Share.event({ uid, title, start, end (ms), location, alarm (minutes before) })",
                                 read: "Share.readEvent(text) → { uid, title, start, end, allDay, location, alarm }" },
        "application/gpx+xml": { what: "a trip or route", data: "GPX 1.1, one track a leg",
                                 make: "Share.gpx({ name, legs: [{ line, mode, walk, from, to, start, end, shape }] })",
                                 read: "Share.readGpx(text) → { name, legs }" },
        "notification":        { what: "something to tell you elsewhere (the phone pings)", data: "the text",
                                 make: "{ type: \"notification\", data: text, label: title }", read: "the data" },
        "do-not-disturb":      { what: "do not disturb on or off (the automations)", data: "on or off",
                                 make: "{ type: \"do-not-disturb\", data: \"on\", label }", read: "the data: \"on\" or \"off\"" },
        "brightness":          { what: "the screen's brightness (the automations)", data: "a percentage, 1–100: \"40\"", settable: true,
                                 make: "{ type: \"brightness\", data: \"40\", label }", read: "parseInt(the data)" },
        "map-scheme":          { what: "the map light or dark (the automations)", data: "auto, light or dark", settable: true,
                                 make: "{ type: \"map-scheme\", data: \"dark\", label }", read: "the data" },
        "picture":             { what: "pictures: one or more picture files", data: "file: URIs (RFC 8089), one a line: file:///home/me/Pictures/shot.png",
                                 make: "Share.picture(path or [paths], label)", read: "Share.pictureFiles(text) → [paths], or [] when any line isn't one" }
    })
    // the types an automation may set ("set": { "brightness": 40 }): sent when its time starts, withdrawn when it
    // ends, and the receiver puts back what was there before (elements/Automations.qml)
    readonly property var settable: Object.keys(formats).filter(t => formats[t].settable)
    readonly property var questionInfo: ({
        "leave-by": { what: "when to leave to be somewhere in time",
                      ask: "{ to: geo: URI, from: geo: URI (home), arrive: ms, modes: [\"transit\", \"walk\", \"bike\", \"car\"] }",
                      answer: "[{ mode, leave: ms, duration: s, label }]; [] none in time; null: not one it answers" },
        "weather":  { what: "the weather now at the bar's place (the automations)", ask: "{}",
                      answer: "{ condition: clear|partly|cloudy|fog|rain|sleet|snow|thunder, temp: °C, place, hours: [{ at: ms, condition }] (the next hours), days: [{ date: YYYY-MM-DD, condition, min, max }] (°C, the next days) }; null: not known" },
        "events":   { what: "the calendar's events between two times (the automations)", ask: "{ from: ms, to: ms }",
                      answer: "[{ title, calendar, start: ms, end: ms, allDay }]; null: not known" }
    })
    readonly property var types: Object.keys(formats)
    readonly property var questions: Object.keys(questionInfo)
    property var receivers: ({})        // id → { types, label, icon, receive, state?, withdraw?, answers?, shows?, view?, builtIn? }
    property int changes: 0             // bumped when receivers come or go, or say they've changed (bindings on targets and state re-run)

    function accept(id, r) { receivers[id] = r; changes++ }
    function changed() { changes++ }    // a receiver: what its state() answers may have changed
    function drop(id) { delete receivers[id]; changes++ }
    // a receiver that opens its pill to show what came ("view": true, or "shows": the map) takes things only
    // while that pill is on a bar: kept for its services alone (config.json "services"), there's nothing
    // to open. Its answers hold either way. (The pill: the receiver id's first part, "departures.trip".)
    // the extras are opt-in (config.json "extras": { "weather.now": true }, Config.extraOn): one not turned
    // on is as if its pill weren't there, nothing sent to it, no question asked of it. The bar's own
    // (builtIn: Copy, Open in the browser) are always there
    function off(id) { const r = receivers[id]; return !(r?.builtIn) && !Config.extraOn(id) }
    function open(id) {
        const r = receivers[id];
        return !!r && !off(id) && (!(r.view || r.shows) || r.builtIn || Config.onBar(id.split(".")[0]));
    }
    // ── claims: notifications a pill shows itself (its receiver's "claims": note → true), so the bell
    // leaves them out (pills/notification/Notifs.qml). note: { app, entry (desktop entry), summary, body
    // (plain text) }. Only while the extra is on and, with "view", its pill on a bar. The first that
    // claims it, or "" ──
    function claimedBy(note) {
        changes;
        for (const id of Object.keys(receivers)) {
            const r = receivers[id];
            if (typeof r.claims !== "function" || off(id)) continue;
            if (r.view && !Config.onBar(id.split(".")[0])) continue;
            try { if (r.claims(note) === true) return id } catch (e) { console.warn(`Share: ${id}'s claims: ${e}`) }
        }
        return "";
    }
    // who takes a type; with `from` (the asking pill): where it sent that type last comes first
    function targets(type, except, from) {
        changes;
        const last = from ? lastUsed.items?.[from + "|" + type] ?? "" : "";
        const rank = id => id === last ? 0 : receivers[id].builtIn ? 2 : 1;
        return Object.keys(receivers).filter(id => id !== except && (receivers[id].types ?? []).includes(type) && open(id))
            .sort((a, b) => rank(a) - rank(b))
            .map(id => ({ id: id, label: typeof receivers[id].label === "function" ? receivers[id].label() : receivers[id].label,
                          icon: receivers[id].icon ?? "" }));
    }

    // ── ids: the sender's name and a hash of its key (the key may say what the thing is: the hash keeps
    // it out of the receivers' files); no key: a new one each time ──
    function hash(t) {
        // two FNV-1a passes, about 64 bits in base 36 (not a secret: only so the key can't be read back)
        let h1 = 0x811c9dc5, h2 = 0x050c5d1f;
        const s = String(t);
        for (let i = 0; i < s.length; i++) {
            const c = s.charCodeAt(i);
            h1 = Math.imul(h1 ^ c, 0x01000193) >>> 0;
            h2 = Math.imul(h2 ^ c, 0x01000193) >>> 0;
            h2 = (h2 ^ (h2 >>> 13)) >>> 0;
        }
        return h1.toString(36) + h2.toString(36);
    }
    function validFrom(from) { return /^[a-z][a-z0-9_-]{0,40}$/.test(String(from ?? "")) }
    function newId(from) {
        return (validFrom(from) ? from : "outside") + ":" + Date.now().toString(36) + Math.floor(Math.random() * 1e9).toString(36);
    }
    function idOf(from, key) {
        return validFrom(from) && key !== undefined && key !== null && String(key) !== "" ? from + ":" + hash(key) : "";
    }
    function own(id, from) { return validFrom(from) && String(id ?? "").startsWith(from + ":") }

    // where each pill sent each type last ("calendar|text/calendar" → "clock.alarm"): first next time
    // (share-last.json in the state folder; only which receiver, nothing of what was sent)
    readonly property var lastUsed: lastFile.adapter
    StateFile { id: lastFile; name: "share-last.json"; onLoaded: root.changes++; JsonAdapter { property var items: ({}) } }
    function remember(from, type, to) {
        if (!validFrom(from) || lastUsed.items?.[from + "|" + type] === to) return;
        const o = Object.assign({}, lastUsed.items ?? {});
        o[from + "|" + type] = to;
        lastUsed.items = o;
        changes++;
    }
    function send(parcel, to) {
        const r = receivers[to];
        if (!r || !parcel || !(r.types ?? []).includes(parcel.type) || !open(to)) return null;
        if (!r.builtIn) remember(parcel.from, parcel.type, to);      // (Copy isn't a place things go)
        const id = /^outside:/.test(parcel.id ?? "") ? parcel.id : idOf(parcel.from, parcel.key) || newId(parcel.from);
        const p = { type: parcel.type, data: parcel.data, label: parcel.label ?? "", from: validFrom(parcel.from) ? parcel.from : "outside", id: id };
        let got = null;
        try { got = r.receive(p) } catch (e) { console.warn(`share: ${to} couldn't take it: ${e}`) }
        const ok = got !== null && got !== undefined && got !== false;
        return { to: to, id: id, ok: ok, info: ok ? String(typeof got === "object" ? got.info ?? "" : got) : "" };
    }
    function state(receipt) {
        changes;
        const r = receipt ? receivers[receipt.to] : null;
        if (!r || !r.state) return undefined;
        const s = r.state(String(receipt.id));
        return ["active", "done", "gone"].includes(s) ? s : undefined;
    }
    function withdraw(receipt, from) {
        if (!receipt) return;
        const id = String(receipt.id ?? "");
        // (an id without a name: a receipt from before the ids, the receiver's own id, kept by the sender)
        if (!own(id, from) && id.includes(":")) { console.warn(`share: ${from} can't take back ${id}: not its own`); return }
        const r = receivers[receipt.to];
        if (r && r.withdraw) r.withdraw(id);
    }

    // ── a receiver's ledger: the ids it was sent → what it made of them (an alarm's id, an event's uid),
    // kept in the pill's own state file, so they survive restarts; the ids are hashes, nothing in it
    // says what the things were. (Made here, not a file of its own: a new type isn't there yet when a
    // hot reload comes between the files of an update.)
    //     readonly property var ledger: Share.ledger("clock-share.json")
    //     ledger.remember(parcel.id, alarm.id)    ledger.find(parcel.id) → alarm.id or ""
    //     ledger.forget(parcel.id)                 ledger.idsOf(alarm.id) → the ids that made it
    //     ledger.ready                             read (before that, find() can't say: state() undefined)
    property var ledgers: ({})
    function ledger(name) {
        if (!ledgers[name]) ledgers[name] = ledgerMaker.createObject(root, { name: name });
        return ledgers[name];
    }
    Component {
        id: ledgerMaker
        QtObject {
            id: lg
            property string name
            property bool ready: false
            readonly property var items: data.items ?? ({})         // id → local
            function remember(id, local) { const o = Object.assign({}, items); o[id] = String(local); data.items = o }
            function find(id) { return items[id] ?? "" }
            function forget(id) { if (id in items) { const o = Object.assign({}, items); delete o[id]; data.items = o } }
            function idsOf(local) { return Object.keys(items).filter(k => items[k] === String(local)) }
            readonly property StateFile file: StateFile {
                name: lg.name
                onLoaded: lg.ready = true
                onLoadFailed: lg.ready = true
                JsonAdapter { id: data; property var items: ({}) }
            }
        }
    }

    // ── what's on the bar now, for whoever builds a pill (or asks the bar from a script: ipc call share
    // catalog): every receiver, what it takes and answers and whether it can say what became of
    // something; every format and question, how to make it and read it, and who takes or answers it ──
    function catalog() {
        changes;
        const name = r => typeof r.label === "function" ? r.label() : r.label;
        const rs = Object.keys(receivers).sort().map(id => {
            const r = receivers[id];
            return { id: id, label: name(r), icon: r.icon ?? "", takes: r.types ?? [], answers: Object.keys(r.answers ?? {}),
                     state: !!r.state, withdraw: !!r.withdraw, shows: !!r.shows, claims: typeof r.claims === "function", builtIn: !!r.builtIn, on: !off(id) };
        });
        return {
            receivers: rs,
            formats: types.map(t => Object.assign({ type: t, takenBy: rs.filter(r => r.takes.includes(t)).map(r => r.id) }, formats[t])),
            questions: questions.map(q => Object.assign({ question: q, answeredBy: rs.filter(r => r.answers.includes(q)).map(r => r.id) }, questionInfo[q])),
            send: "Share.send({ type, data, label, from: \"<your pill>\", key: \"<what it is to you>\" }, \"<receiver id>\") → { to, id, ok, info }; Share.state(receipt), Share.withdraw(receipt, \"<your pill>\")",
            ask: "const q = Share.ask(\"<question>\", { … }); Share.answers(q) → [{ by, label, icon, answer }]"
        };
    }

    // ── ask: a question to every pill that answers it; answers kept 15 min, by the question ──
    readonly property int askKeep: 15 * 60000
    readonly property int askWait: 30000
    property var asked: ({})            // key → { at (ms), answers: { by: answer }, waiting: [by…] }
    function ask(question, q) {
        if (!questions.includes(question)) { console.warn(`share: no question "${question}"`); return "" }
        const key = question + "|" + JSON.stringify(q);
        const old = asked[key];
        if (old && (Date.now() - old.at < askKeep || old.waiting.length)) return key;
        const entry = { at: Date.now(), answers: {}, waiting: [] };
        const all = {};
        for (const k of Object.keys(asked)) if (Date.now() - asked[k].at < askKeep || asked[k].waiting.length) all[k] = asked[k];
        all[key] = entry;
        asked = all;
        for (const by of Object.keys(receivers)) {
            const fn = receivers[by].answers?.[question];
            if (!fn || off(by)) continue;
            entry.waiting.push(by);
            let done = false;
            const reply = answer => {
                if (done) return;
                done = true;
                entry.waiting = entry.waiting.filter(x => x !== by);
                if (asked[key] === entry && answer !== null && answer !== undefined) entry.answers[by] = answer;   // (late, or asked anew: dropped)
                changes++;
            };
            const t = askTimer.createObject(root, { reply: reply });
            t.start();
            Qt.callLater(() => { try { fn(q, reply) } catch (e) { console.warn(`share: ${by} couldn't answer: ${e}`); reply(null) } });
        }
        changes++;
        return key;
    }
    Component { id: askTimer; Timer { property var reply; interval: root.askWait; onTriggered: { reply(null); destroy() } } }
    function answers(key) {
        changes;
        const e = asked[key];
        if (!e) return [];
        return Object.keys(e.answers).filter(by => receivers[by] && !off(by)).map(by => ({
            by: by, answer: e.answers[by], icon: receivers[by].icon ?? "",
            label: typeof receivers[by].label === "function" ? receivers[by].label() : receivers[by].label }));
    }
    function waiting(key) { changes; return (asked[key]?.waiting ?? []).length > 0 }

    // ── a parcel from outside (a script, the phone): shown, never acted on by itself. One receiver that
    // only shows (the map) takes it; otherwise a notification asks where it goes ──
    // (what comes in is anyone's who runs as you: a known kind of type name, not too big, shown as plain
    // text, one question at a time; receivers check the data themselves before they use it)
    readonly property int maxData: 65536
    // "show it" (a pill's own button, like departures' map button): the one receiver that only shows
    // that type takes it; several: a notification asks which (as for what comes from outside)
    function showers(type) { changes; return targets(type).filter(t => receivers[t.id].shows) }
    function show(parcel) {
        const all = showers(parcel?.type);
        if (all.length === 1) return send(parcel, all[0].id);
        if (all.length > 1) askWhere(parcel, all, plain(parcel.label || ""));
        return null;
    }
    function incoming(parcel) {
        if (!parcel || !/^[a-z][\w.+-]*(\/[\w.+-]+)?$/i.test(String(parcel.type ?? "")) || !parcel.data) return;
        if (String(parcel.data).length > maxData || String(parcel.label ?? "").length > 500) return;
        const app = /^[a-z][\w-]*$/i.test(String(parcel.app ?? "")) ? parcel.app : "";
        parcel = { type: parcel.type, data: parcel.data, label: parcel.label, id: newId("outside") };
        // an app's own receiver isn't offered what that app sent (Snaps' pictures don't go back to Snaps)
        const all = targets(parcel.type).filter(t => !app || receivers[t.id].app !== app);
        const shows = all.filter(t => receivers[t.id].shows);
        if (shows.length === 1) { send(parcel, shows[0].id); return }
        if (!all.length) {
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", Language.t("bar.nothing_on_the_bar_takes_this"), plain(parcel.label || parcel.data)]);
            return;
        }
        askWhere(parcel, all, plain(parcel.label ? parcel.label + "\n" + parcel.data : parcel.data));
    }
    // "Where should this go?": one question at a time, in ONE notification (a flood isn't a pile of
    // them). A parcel that comes while a question is still open takes that notification over (its
    // id, notify-send -r): the newest is asked about, the unanswered one goes. Before, the later ones
    // were dropped without a word for as long as the first question stayed unanswered (review 2026-12-09).
    function askWhere(parcel, takers, body) {
        // (busy: a question open, or one already waiting to take it over: the newest wins)
        const busy = asking.running || asking.next !== null;
        const cmd = ["notify-send", "-a", "ostrobar", "-i", "document-send", "-p"]
            .concat(busy && asking.nid > 0 ? ["-r", String(asking.nid)] : [])
            .concat([].concat(...takers.slice(0, 6).map(t => ["-A", t.id + "=" + t.label])))
            .concat([Language.t("bar.where_should_this_go"), body]);
        if (busy) { asking.next = { parcel: parcel, command: cmd }; if (asking.running) asking.running = false; return }
        asking.parcel = parcel; asking.nid = 0; asking.command = cmd; asking.running = true;
    }
    Process {
        id: asking
        property var parcel: null
        property int nid: 0                 // the notification's id (notify-send -p prints it first)
        property var next: null             // the question taking over, once this one has stopped
        stdout: SplitParser {
            onRead: line => {
                const t = line.trim();
                if (/^\d+$/.test(t) && asking.nid === 0) asking.nid = Number(t);
                else if (root.receivers[t]) root.send(asking.parcel, t);
            }
        }
        onRunningChanged: if (!running && next) {
            const n = next; next = null;
            parcel = n.parcel; nid = 0; command = n.command; running = true;
        }
    }

    // text for a notification: its markup characters escaped (the bar's notifications show styled text:
    // a tag in a shared name mustn't become a link or a picture fetched from anywhere), and not too long
    function plain(t) {
        const s = String(t ?? "");
        return (s.length > 300 ? s.slice(0, 300) + "…" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }
    function decode(t) { try { return decodeURIComponent(String(t).replace(/\+/g, " ")) } catch (e) { return "" } }

    // ── pictures: file: URIs made and read (RFC 8089), one a line. Read: each a local absolute path with
    // a picture's ending, nothing else (no host, no query, no ".." to climb out with); one that isn't
    // makes it all nothing. At most 100 ──
    function picture(paths, label) {
        const all = [].concat(paths).map(String);
        return { type: "picture", data: all.map(p => "file://" + p.split("/").map(encodeURIComponent).join("/")).join("\n"),
                 label: label ?? (all.length === 1 ? all[0].split("/").pop() : Language.t("bar.pictures", { count: all.length })) };
    }
    function pictureFiles(text) {
        const lines = String(text ?? "").split(/\r?\n/).map(l => l.trim()).filter(l => l);
        if (!lines.length || lines.length > 100) return [];
        const paths = lines.map(l => {
            const m = /^file:\/\/(\/[^?#\s]*)$/.exec(l);
            let path = "";
            try { path = m ? decodeURIComponent(m[1]) : "" } catch (e) { return "" }
            if (!path || /[\n\0]/.test(path) || path.split("/").includes("..")) return "";
            return /\.(png|jpe?g|webp|gif|avif|heic|heif|jxl|tiff?|bmp|ico|tga|qoi|pnm|pbm|pgm|ppm)$/i.test(path) ? path : "";
        });
        return paths.includes("") ? [] : paths;
    }
    function pictureType(path) {
        const e = String(path).split(".").pop().toLowerCase();
        return "image/" + ({ jpg: "jpeg", tif: "tiff", svg: "svg+xml" }[e] ?? e);
    }

    // ── places: a geo: URI made and read (RFC 5870), and the links map sites and phones share ──
    function geo(lat, lon, label) {
        const r = n => String(Math.round(n * 1e6) / 1e6);
        return { type: "geo", data: "geo:" + r(lat) + "," + r(lon) + (label ? "?q=" + encodeURIComponent(label) : ""),
                 label: label || (r(lat) + ", " + r(lon)) };
    }
    // a place from a geo: URI or a map link (OpenStreetMap, Google Maps, Apple Maps, OsmAnd …) →
    // { lat, lon, label } or null. Short links (maps.app.goo.gl) aren't places until they're followed.
    function place(text) {
        const s = String(text ?? "").trim().slice(0, 4096);
        let m = /^geo:(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)(?:,[^;?]*)?(?:;[^?]*)?(?:\?(.*))?$/i.exec(s);
        if (m) {
            const q = /(?:^|&)q=([^&]*)/.exec(m[3] ?? "");
            let label = q ? decode(q[1]) : "";
            const inner = /^(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)\((.*)\)$/.exec(label);   // geo:0,0?q=lat,lon(Name)
            if (inner) return check(+inner[1], +inner[2], inner[3]);
            if (+m[1] === 0 && +m[2] === 0 && label) return null;                       // an address only: search it
            return check(+m[1], +m[2], label);
        }
        const tries = [
            /[?&]mlat=(-?\d+(?:\.\d+)?)&mlon=(-?\d+(?:\.\d+)?)/,              // openstreetmap.org/?mlat=…&mlon=…
            /#map=\d+(?:\.\d+)?\/(-?\d+(?:\.\d+)?)\/(-?\d+(?:\.\d+)?)/,       // openstreetmap.org/#map=z/lat/lon
            /@(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)(?:,\d|z|$|\/)/,             // google.com/maps/@lat,lon,17z
            /[?&](?:q|ll|daddr|destination|query)=(-?\d+(?:\.\d+)?),\s*(-?\d+(?:\.\d+)?)/,   // ?q=lat,lon (Google, Apple)
            /[?&]lat=(-?\d+(?:\.\d+)?)&(?:lon|lng)=(-?\d+(?:\.\d+)?)/            // OsmAnd, others
        ];
        for (const re of tries) {
            m = re.exec(s);
            if (m) return check(+m[1], +m[2], "");
        }
        return null;
    }
    function check(lat, lon, label) {
        return isFinite(lat) && isFinite(lon) && Math.abs(lat) <= 90 && Math.abs(lon) <= 180 ? { lat: lat, lon: lon, label: label } : null;
    }
    // a link from outside (a notification's text, a mail) opened only when it's one web or mail link:
    // http(s): or mailto:, no spaces; anything else (file:, a desktop file, an app's own scheme) isn't
    function webLink(url) {
        const u = String(url ?? "").trim();
        return /^(https?:\/\/|mailto:)[^\s]+$/i.test(u) ? u : "";
    }
    function openLink(url) {
        const u = webLink(url);
        if (u) Qt.openUrlExternally(u);
        else console.warn(`a link not opened (not http, https or mailto): ${String(url).slice(0, 80)}`);
        return u !== "";
    }
    function osmLink(p) { return "https://www.openstreetmap.org/?mlat=" + p.lat + "&mlon=" + p.lon + "#map=16/" + p.lat + "/" + p.lon }

    // a parcel as text a person reads (a mail, a message): { title, text }, or null for a type that has no
    // such text (a trip) or data that isn't what its type says. A place: its name and a map link; an event:
    // its title, when and where; text and links as they are
    function asText(p) {
        const data = String(p?.data ?? "").slice(0, maxData);
        switch (p?.type) {
        case "text/plain": case "text/uri-list":
            return data.trim() ? { title: String(p.label ?? ""), text: data } : null;
        case "geo": {
            const pl = place(data);
            return pl ? { title: pl.label || String(p.label ?? ""), text: (pl.label ? pl.label + "\n" : "") + osmLink(pl) } : null;
        }
        case "text/calendar": {
            const e = readEvent(data);
            if (!e) return null;
            const day = d => Language.locale.toString(d, "dddd d MMMM yyyy");
            const s = new Date(e.start), en = new Date(e.end);
            const when = e.allDay ? day(s)
                : s.toDateString() === en.toDateString() ? day(s) + " " + DateTime.time(e.start) + (e.end > e.start ? "–" + DateTime.time(e.end) : "")
                : day(s) + " " + DateTime.time(e.start) + " – " + day(en) + " " + DateTime.time(e.end);
            return { title: e.title || String(p.label ?? ""), text: [e.title, when, e.location].filter(x => x).join("\n") };
        }
        }
        return null;
    }

    // ── events: an iCalendar event made and read (RFC 5545) ──
    // event({ uid, title, start, end (ms), location?, alarm? (minutes before the start; left out: none) })
    //   → a text/calendar parcel: one VEVENT, times in UTC, with a VALARM when alarm is given
    function event(e) {
        const esc = t => String(t ?? "").replace(/\\/g, "\\\\").replace(/;/g, "\\;").replace(/,/g, "\\,").replace(/\r?\n/g, "\\n");
        const utc = ms => new Date(ms).toISOString().replace(/[-:]/g, "").replace(/\.\d+/, "");
        const fold = l => { const c = Array.from(l); let o = c.slice(0, 60).join("");     // (by characters: an emoji stays whole)
                            for (let i = 60; i < c.length; i += 60) o += "\r\n " + c.slice(i, i + 60).join(""); return o };
        const lines = ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//ostrobar//share//EN", "BEGIN:VEVENT",
                       "UID:" + e.uid, "DTSTAMP:" + utc(Date.now()), "DTSTART:" + utc(e.start), "DTEND:" + utc(e.end ?? e.start),
                       "SUMMARY:" + esc(e.title)];
        if (e.location) lines.push("LOCATION:" + esc(e.location));
        if (e.alarm !== undefined && e.alarm !== null)
            lines.push("BEGIN:VALARM", "ACTION:DISPLAY", "DESCRIPTION:" + esc(e.title),
                       "TRIGGER:" + (e.alarm > 0 ? "-PT" + Math.round(e.alarm) + "M" : "PT0S"), "END:VALARM");
        lines.push("END:VEVENT", "END:VCALENDAR");
        return { type: "text/calendar", data: lines.map(fold).join("\r\n") + "\r\n", label: String(e.title ?? "") };
    }
    // a text/calendar parcel's (first) event → { uid, title, start, end (ms), allDay, location, alarm
    // (minutes before the start, null: none) } or null. Times in UTC (…Z) or local (floating, or with a
    // TZID: read as this computer's zone); a date alone is a whole day.
    function readEvent(text) {
        const s = String(text ?? "").slice(0, maxData).replace(/\r?\n[ \t]/g, "");
        const b = s.indexOf("BEGIN:VEVENT"), en = s.indexOf("END:VEVENT", b);
        if (b < 0 || en < 0) return null;
        const body = s.slice(b, en);
        const vb = body.indexOf("BEGIN:VALARM"), ve = body.indexOf("END:VALARM", vb);
        const own = vb < 0 ? body : body.slice(0, vb) + (ve < 0 ? "" : body.slice(ve));
        const prop = (src, name) => {
            const m = new RegExp("(?:^|\\n)" + name + "(;[^:\\r\\n]*)?:([^\\r\\n]*)", "i").exec(src);
            return m ? { params: m[1] ?? "", value: m[2] } : null;
        };
        const unesc = t => t.replace(/\\([\\;,nN])/g, (x, c) => c === "n" || c === "N" ? "\n" : c);
        const time = p => {
            const m = p ? /^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?$/.exec(p.value.trim()) : null;
            if (!m) return null;
            const a = [+m[1], +m[2] - 1, +m[3], +(m[4] ?? 0), +(m[5] ?? 0), +(m[6] ?? 0)];
            return { ms: m[7] ? Date.UTC(...a) : new Date(...a).getTime(), day: m[4] === undefined };
        };
        const uid = prop(own, "UID")?.value.trim() ?? "";
        const st = time(prop(own, "DTSTART"));
        if (!/^[\w.@+=-]{1,200}$/.test(uid) || uid.startsWith(".") || !st || !isFinite(st.ms)) return null;
        const et = time(prop(own, "DTEND"));
        let alarm = null;
        const tr = vb < 0 ? null : prop(body.slice(vb), "TRIGGER");
        const d = tr ? /^(-)?P(?:(\d+)W)?(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$/.exec(tr.value.trim()) : null;
        if (d && !/RELATED=END/i.test(tr.params)) {
            const mins = (+(d[2] ?? 0)) * 10080 + (+(d[3] ?? 0)) * 1440 + (+(d[4] ?? 0)) * 60 + (+(d[5] ?? 0)) + Math.floor((+(d[6] ?? 0)) / 60);
            alarm = d[1] ? mins : -mins;
        }
        return { uid: uid, title: unesc(prop(own, "SUMMARY")?.value ?? "").slice(0, 500), start: st.ms,
                 end: et && isFinite(et.ms) && et.ms >= st.ms ? et.ms : st.ms, allDay: st.day,
                 location: unesc(prop(own, "LOCATION")?.value ?? "").slice(0, 500), alarm: alarm };
    }

    // ── trips: a route made and read as GPX 1.1 (application/gpx+xml) ──
    // gpx({ name, legs: [{ line, mode, walk, from, to, start, end (ms), shape: [[lat, lon], …] }] })
    //   → a parcel: one track a leg, its name the line ("" walking), its type the mode ("walk"), its
    //   first and last point named from/to and timed start/end
    function gpx(t) {
        const esc = s => String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
        const iso = ms => isFinite(ms) && ms > 0 ? new Date(ms).toISOString().replace(/\.\d+Z$/, "Z") : "";
        const r = n => String(Math.round(n * 1e5) / 1e5);
        const trks = (t.legs ?? []).map(l => {
            const pts = (l.shape ?? []).filter(p => check(+p[0], +p[1], ""));
            const pt = (p, i) => {
                const end = i === 0 ? [l.start, l.from] : i === pts.length - 1 ? [l.end, l.to] : null;
                return `<trkpt lat="${r(p[0])}" lon="${r(p[1])}">` + (end && iso(end[0]) ? `<time>${iso(end[0])}</time>` : "")
                     + (end && end[1] ? `<name>${esc(end[1])}</name>` : "") + "</trkpt>";
            };
            return `<trk><name>${esc(l.walk ? "" : l.line)}</name><type>${esc(l.walk ? "walk" : l.mode || "transit")}</type>`
                 + `<trkseg>${pts.map(pt).join("")}</trkseg></trk>`;
        });
        return { type: "application/gpx+xml", label: String(t.name ?? ""),
                 data: `<?xml version="1.0" encoding="UTF-8"?>\n<gpx version="1.1" creator="ostrobar" xmlns="http://www.topografix.com/GPX/1/1">`
                     + `<metadata><name>${esc(t.name)}</name></metadata>${trks.join("")}</gpx>\n` };
    }
    // every match of a /g regex in a text (QML's JavaScript has no String.matchAll)
    function every(re, s) {
        const out = [];
        re.lastIndex = 0;
        for (let m = re.exec(s); m && out.length < 10000; m = re.exec(s)) { out.push(m); if (!m[0]) re.lastIndex++ }
        return out;
    }
    // a GPX text → { name, legs: [{ line, mode, walk, from, to, start, end (ms, 0: none), shape }] }
    // (its tracks; a route's points (rtept) as one leg), or null: no points in it
    function readGpx(text) {
        const s = String(text ?? "").slice(0, maxData);
        const un = x => String(x ?? "").replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, "$1").replace(/&lt;/g, "<").replace(/&gt;/g, ">")
            .replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&amp;/g, "&").trim().slice(0, 200);
        const tag = (src, name) => { const m = new RegExp(`<${name}>([\\s\\S]*?)</${name}>`).exec(src); return m ? un(m[1]) : "" };
        const points = (src, kind) => every(new RegExp(`<${kind}\\b([^>]*?)(?:/>|>([\\s\\S]*?)</${kind}>)`, "g"), src).map(m => {
            const a = n => { const x = new RegExp(`\\b${n}\\s*=\\s*["']([^"']*)["']`).exec(m[1]); return x ? +x[1] : NaN };
            return { lat: a("lat"), lon: a("lon"), time: Date.parse(tag(m[2] ?? "", "time")) || 0, name: tag(m[2] ?? "", "name") };
        }).filter(p => check(p.lat, p.lon, ""));
        const leg = (src, kind) => {
            const p = points(src, kind);
            const type = tag(src.replace(/<trkseg>[\s\S]*$|<rtept[\s\S]*$/, ""), "type");
            return p.length ? { line: tag(src.replace(/<trkseg>[\s\S]*$|<rtept[\s\S]*$/, ""), "name"), mode: type === "walk" ? "" : type,
                                walk: type === "walk", from: p[0].name, to: p[p.length - 1].name, start: p[0].time,
                                end: p[p.length - 1].time, shape: p.map(x => [x.lat, x.lon]) } : null;
        };
        const legs = every(/<trk>([\s\S]*?)<\/trk>/g, s).map(m => leg(m[1], "trkpt"))
            .concat(every(/<rte>([\s\S]*?)<\/rte>/g, s).map(m => leg(m[1], "rtept"))).filter(l => l);
        return legs.length ? { name: tag(/<metadata>([\s\S]*?)<\/metadata>/.exec(s)?.[1] ?? "", "name"), legs: legs } : null;
    }

    // ── the bar's own receivers: the clipboard, and the browser (a place as an OpenStreetMap link) ──
    Component.onCompleted: {
        accept("bar.clipboard", { types: ["geo", "text/plain", "text/uri-list", "picture"], label: () => Language.t("bar.copy"), icon: "clipboard", builtIn: true,
            receive: p => {
                if (p.type === "picture") {
                    // one picture: the picture itself (pasted into a chat or an editor); several: the files (a file manager)
                    const files = pictureFiles(p.data);
                    if (!files.length) return null;
                    Quickshell.execDetached(files.length === 1
                        ? ["sh", "-c", 'exec wl-copy --type "$1" < "$2"', "sh", pictureType(files[0]), files[0]]
                        : ["wl-copy", "--type", "text/uri-list", "--", picture(files).data]);
                    return "";
                }
                Quickshell.execDetached(["wl-copy", "--", p.type === "geo" ? (place(p.data) ? osmLink(place(p.data)) : p.data) : p.data]);
                return "";
            } });
        accept("bar.browser", { types: ["geo", "text/uri-list"], label: () => Language.t("bar.open_in_the_browser"), icon: "web", builtIn: true,
            receive: p => {
                const url = p.type === "geo" ? (place(p.data) ? osmLink(place(p.data)) : "") : String(p.data).split("\n")[0].trim();
                if (!/^https?:\/\/[^\s]+$/i.test(url)) return null;     // (one web link: not file:, not a command)
                Qt.openUrlExternally(url);
                return "";
            } });
        snapsThere.running = true;
        wallpaperOffer();
    }
    // ── the wallpaper: one picture as the wallpaper of the theme on now (config.json "wallpaper"
    // "pictures"[theme]: theming/apply.py shows it; Theme re-applies when that changes), that theme only.
    // Offered while the wallpaper follows the theme (themeApps "wallpaper"); its ledger keeps what it
    // replaced, so taking it back puts that back ──
    readonly property var wallLedger: ledger("wallpaper-share.json")
    function wallPics() { const p = Config.wallpaper.pictures; return p && typeof p === "object" && !Array.isArray(p) ? JSON.parse(JSON.stringify(p)) : {} }
    function wallSet(key, path) {
        const p = wallPics();
        if (path) p[key] = path; else delete p[key];
        Config.setMembers("wallpaper", { pictures: Object.keys(p).length ? p : null });
    }
    function wallpaperOffer() {
        if (Config.themeApps.wallpaper === false) { if (receivers["bar.wallpaper"]) drop("bar.wallpaper"); return }
        if (receivers["bar.wallpaper"]) return;
        accept("bar.wallpaper", { types: ["picture"], label: () => Language.t("bar.wallpaper"), icon: "image", builtIn: true,
            receive: p => {
                const files = pictureFiles(p.data);
                if (files.length !== 1) {
                    if (files.length > 1) Quickshell.execDetached(["notify-send", "-a", "ostrobar", Language.t("bar.wallpaper"), Language.t("bar.wallpaper_one_picture")]);
                    return null;
                }
                const key = Theme.name, now = wallPics(), old = now[key];
                // (the ones gone by now, replaced or taken back, forgotten: its file stays small)
                for (const id of Object.keys(wallLedger.items)) {
                    try { const w = JSON.parse(wallLedger.items[id]); if (id !== p.id && now[w.key] !== w.path) wallLedger.forget(id) } catch (e) { wallLedger.forget(id) }
                }
                // (the same id again, the same thing: what it replaced the first time stays what comes back)
                const before = wallLedger.find(p.id);
                wallLedger.remember(p.id, JSON.stringify({ key: key, path: files[0], old: before ? JSON.parse(before).old ?? null : old ?? null }));
                wallSet(key, files[0]);
                changed();
                return Language.t("bar.wallpaper_for", { theme: (Theme.theme.name ?? Theme.scheme) + (Theme.variant ? " " + Theme.variant : "") });
            },
            // active while that theme's picture is still this one; else gone (replaced, or taken back)
            state: id => {
                const s = wallLedger.find(id);
                if (!s) return undefined;
                const w = JSON.parse(s);
                return wallPics()[w.key] === w.path ? "active" : "gone";
            },
            withdraw: id => {
                const s = wallLedger.find(id);
                if (!s) return;
                const w = JSON.parse(s);
                if (wallPics()[w.key] === w.path) wallSet(w.key, typeof w.old === "string" ? w.old : null);
                wallLedger.forget(id);
                changed();
            } });
    }
    Connections { target: Config; function onThemeAppsChanged() { root.wallpaperOffer() } function onWallpaperChanged() { root.changed() } }
    // Snaps (a picture viewer and organiser), when it's installed: a picture into one of its albums. Snaps
    // asks which album, in its window, and moves the picture into its library (where: asked the first
    // time, then remembered for the album)
    Process {
        id: snapsThere
        command: ["sh", "-c", "command -v snaps"]
        onExited: code => {
            if (code !== 0) return;
            root.accept("bar.snaps", { types: ["picture"], label: () => Language.t("bar.snaps_album"), icon: "image", builtIn: true, app: "snaps",
                receive: p => {
                    const files = root.pictureFiles(p.data);
                    if (!files.length) return null;
                    Quickshell.execDetached(["snaps", "add-to-album", "--choose", "--move", "--"].concat(files));
                    return "";
                } });
        }
    }

    IpcHandler {
        target: "share"
        // send(type, data, label): something from outside, shown or asked about (never acted on by itself)
        function send(type: string, data: string, label: string): void { root.incoming({ type: type, data: data, label: label }) }
        // sendFrom(app, …): the same, from an app with a receiver of its own on the bar (Snaps): that one isn't offered
        function sendFrom(app: string, type: string, data: string, label: string): void { root.incoming({ type: type, data: data, label: label, app: app }) }
        // the receivers that take a type, one a line (for scripts)
        function targets(type: string): string { return root.targets(type).map(t => t.id + "\t" + t.label).join("\n") }
        // everything Share has on the bar now, as JSON (receivers, formats, questions: Share.catalog)
        function catalog(): string { return JSON.stringify(root.catalog(), null, 1) }
    }
}
