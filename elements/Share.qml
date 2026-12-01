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
//          for events, application/gpx+xml for routes). Keep this list (and docs/reference/framework.md,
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
// From outside:  qs -p ~/.config/quickshell/ostrobar ipc call share send geo "geo:59.33,18.07" "Stockholm"
//   (or `ostrobar share send …`): shown, never acted on by itself (Share.incoming)
Singleton {
    id: root

    readonly property var types: ["geo", "text/plain", "text/uri-list"]
    property var receivers: ({})        // id → { types, label, icon, receive, has?, withdraw?, shows?, builtIn? }
    property int changes: 0             // bumped when receivers come or go (bindings on targets re-run)

    function accept(id, r) { receivers[id] = r; changes++ }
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

    // ── the bar's own receivers: the clipboard, and the browser (a place as an OpenStreetMap link) ──
    Component.onCompleted: {
        accept("bar.clipboard", { types: ["geo", "text/plain", "text/uri-list"], label: () => L.t("Copy"), icon: "clipboard", builtIn: true,
            receive: p => { Quickshell.execDetached(["wl-copy", "--", p.type === "geo" ? (place(p.data) ? osmLink(place(p.data)) : p.data) : p.data]); return "" } });
        accept("bar.browser", { types: ["geo", "text/uri-list"], label: () => L.t("Open in the browser"), icon: "globe", builtIn: true,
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
