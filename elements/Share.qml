pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Share: one-way handoffs between pills, and from outside, in standard formats. A pill that can take
// something says so once; a pill that has something asks who takes it (elements/SendTo.qml shows them
// as a "Send to…" row) and sends it there. The bar routes and never reads what's sent: the sender
// packs it, the receiver checks and unpacks it. Beside Hooks, which stay for direct calls.
//
// A parcel: { type, data, label }
//   type   a standard format: "geo" (a place: a geo: URI, RFC 5870: "geo:59.3293,18.0686?q=Stockholm"),
//          "text/plain", "text/uri-list" (one link a line); more when a pill needs one (text/calendar
//          for events, application/gpx+xml for trips and routes: Share.gpx / readGpx). Keep this list (and docs/reference/framework.md,
//          "Share") up to date: tests/share_test.js holds pills to it.
//   data   the thing itself, as text in that format
//   label  what a person calls it ("Stockholm Central"), for the chooser and notifications
//
// Receive (usually in a backend's Component.onCompleted):
//   Share.accept("phone.send", { types: ["geo", "text/plain", "text/uri-list"], label: () => L.t("Phone"),
//                icon: "phone", receive: parcel => id-or-null, has: id => bool, withdraw: id => void,
//                shows: false })
//     receive  takes it; gives back an id for it (a receipt), "" when there's nothing to follow up, or
//              null when it can't take this one (it says why itself)
//     has / withdraw   (optional) whether what it took is still there / take it back, by that id
//     shows    (optional) it only shows the parcel (the map): something from outside may go there
//              without asking
// Send:
//   Share.targets("geo")                → [{ id, label, icon }] the receivers that take it (built-in last)
//   const r = Share.send(parcel, "phone.send")   → a receipt { owner, id } (null: not taken)
//   Share.has(r) → true / false (undefined: the owner can't say, or is gone);  Share.withdraw(r)
//   (a receiver calls Share.changed() when what its has() answers may have changed: bindings follow)
// From outside:  qs -p ~/.config/quickshell/ostrobar ipc call share send geo "geo:59.33,18.07" "Stockholm"
//   (or `ostrobar share send …`): shown, never acted on by itself (Share.incoming)
Singleton {
    id: root

    readonly property var types: ["geo", "text/plain", "text/uri-list", "text/calendar", "application/gpx+xml"]
    property var receivers: ({})        // id → { types, label, icon, receive, has?, withdraw?, shows?, builtIn? }
    property int changes: 0             // bumped when receivers come or go, or say they've changed (bindings on targets and has re-run)

    function accept(id, r) { receivers[id] = r; changes++ }
    function changed() { changes++ }    // a receiver: what its has() answers may have changed
    function drop(id) { delete receivers[id]; changes++ }
    function targets(type, except) {
        changes;
        return Object.keys(receivers).filter(id => id !== except && (receivers[id].types ?? []).includes(type))
            .sort((a, b) => (receivers[a].builtIn ? 1 : 0) - (receivers[b].builtIn ? 1 : 0))
            .map(id => ({ id: id, label: typeof receivers[id].label === "function" ? receivers[id].label() : receivers[id].label,
                          icon: receivers[id].icon ?? "" }));
    }
    function send(parcel, to) {
        const r = receivers[to];
        if (!r || !parcel || !(r.types ?? []).includes(parcel.type)) return null;
        const id = r.receive(parcel);
        return id === null || id === undefined ? null : { owner: to, id: String(id) };
    }
    function has(receipt) {
        changes;
        const r = receipt ? receivers[receipt.owner] : null;
        return r && r.has ? !!r.has(receipt.id) : undefined;
    }
    function withdraw(receipt) {
        const r = receipt ? receivers[receipt.owner] : null;
        if (r && r.withdraw) r.withdraw(receipt.id);
    }

    // ── a parcel from outside (a script, the phone): shown, never acted on by itself. One receiver that
    // only shows (the map) takes it; otherwise a notification asks where it goes ──
    // (what comes in is anyone's who runs as you: a known kind of type name, not too big, shown as plain
    // text, one question at a time; receivers check the data themselves before they use it)
    readonly property int maxData: 65536
    function incoming(parcel) {
        if (!parcel || !/^[a-z][\w.+-]*(\/[\w.+-]+)?$/i.test(String(parcel.type ?? "")) || !parcel.data) return;
        if (String(parcel.data).length > maxData || String(parcel.label ?? "").length > 500) return;
        if (ask.running) return;                // (one question at a time: a flood isn't a pile of notifications)
        const all = targets(parcel.type);
        const shows = all.filter(t => receivers[t.id].shows);
        if (shows.length === 1) { send(parcel, shows[0].id); return }
        if (!all.length) {
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", L.t("Nothing on the bar takes this"), plain(parcel.label || parcel.data)]);
            return;
        }
        ask.parcel = parcel;
        ask.command = ["notify-send", "-a", "ostrobar", "-i", "document-send"]
            .concat([].concat(...all.slice(0, 6).map(t => ["-A", t.id + "=" + t.label])))
            .concat([L.t("Where should this go?"), plain(parcel.label ? parcel.label + "\n" + parcel.data : parcel.data)]);
        ask.running = true;
    }
    Process {
        id: ask
        property var parcel: null
        stdout: SplitParser { onRead: line => { const t = line.trim(); if (root.receivers[t]) root.send(ask.parcel, t) } }
    }

    // text for a notification: its markup characters escaped (the bar's notifications show styled text:
    // a tag in a shared name mustn't become a link or a picture fetched from anywhere), and not too long
    function plain(t) {
        const s = String(t ?? "");
        return (s.length > 300 ? s.slice(0, 300) + "…" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }
    function decode(t) { try { return decodeURIComponent(String(t).replace(/\+/g, " ")) } catch (e) { return "" } }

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
    function osmLink(p) { return "https://www.openstreetmap.org/?mlat=" + p.lat + "&mlon=" + p.lon + "#map=16/" + p.lat + "/" + p.lon }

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
        accept("bar.clipboard", { types: ["geo", "text/plain", "text/uri-list"], label: () => L.t("Copy"), icon: "clipboard", builtIn: true,
            receive: p => { Quickshell.execDetached(["wl-copy", "--", p.type === "geo" ? (place(p.data) ? osmLink(place(p.data)) : p.data) : p.data]); return "" } });
        accept("bar.browser", { types: ["geo", "text/uri-list"], label: () => L.t("Open in the browser"), icon: "web", builtIn: true,
            receive: p => {
                const url = p.type === "geo" ? (place(p.data) ? osmLink(place(p.data)) : "") : String(p.data).split("\n")[0].trim();
                if (!/^https?:\/\/[^\s]+$/i.test(url)) return null;     // (one web link: not file:, not a command)
                Qt.openUrlExternally(url);
                return "";
            } });
    }

    IpcHandler {
        target: "share"
        // send(type, data, label): something from outside, shown or asked about (never acted on by itself)
        function send(type: string, data: string, label: string): void { root.incoming({ type: type, data: data, label: label }) }
        // the receivers that take a type, one a line (for scripts)
        function targets(type: string): string { return root.targets(type).map(t => t.id + "\t" + t.label).join("\n") }
    }
}
