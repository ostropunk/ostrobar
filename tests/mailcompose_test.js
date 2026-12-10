// Tests for "Send to → Mail": elements/Share.qml's asText (a parcel as text a person reads) and the mail
// backend's mailto: link (pills/mail/Mail.qml), with fixed examples:
//  1. a place: its name and an OpenStreetMap link; text and links as they are; an event: title, when, where
//  2. what has no text (a trip, a broken event, an empty text) gives null: the receiver refuses it
//  3. mailto: subject and body encoded, nothing else in it (no address, no other header)
//   node tests/mailcompose_test.js      (exit 1 on a failure)
const fs = require("fs");
const path = require("path");

const root = path.join(__dirname, "..");
function pick(file, names) {
    const src = fs.readFileSync(path.join(root, file), "utf8");
    let code = "";
    for (const name of names) {
        const start = src.indexOf(`    function ${name}(`);
        if (start < 0) throw new Error(`no function ${name} in ${file}`);
        const line = src.slice(start, src.indexOf("\n", start));
        const end = /}\s*$/.test(line) && line.split("{").length === line.split("}").length
            ? start + line.length : src.indexOf("\n    }\n", start) + 6;
        code += src.slice(start, end) + "\n";
    }
    return code;
}
const env = `
const maxData = 65536;
const Language = { locale: { toString: (d, f) => d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") } };
const DateTime = { time: ms => { const d = new Date(ms); return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0") } };
`;
const S = new Function(env + pick("elements/Share.qml", ["decode", "place", "check", "osmLink", "readEvent", "asText"]) + pick("pills/mail/Mail.qml", ["mailto"])
    + "return { asText, mailto };")();

let bad = 0;
function check(name, ok, detail) {
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || detail === undefined ? "" : ": " + JSON.stringify(detail)}`);
    if (!ok) bad++;
}

// 1. what each type reads as
let t = S.asText({ type: "geo", data: "geo:59.3293,18.0686?q=Riksdagen", label: "x" });
check("a place: its name and a map link", t && t.title === "Riksdagen"
      && t.text === "Riksdagen\nhttps://www.openstreetmap.org/?mlat=59.3293&mlon=18.0686#map=16/59.3293/18.0686", t);
t = S.asText({ type: "text/plain", data: "Hej\nhopp", label: "A note" });
check("text: as it is, the label its title", t && t.title === "A note" && t.text === "Hej\nhopp", t);
t = S.asText({ type: "text/uri-list", data: "https://a.example/1\nhttps://b.example/2", label: "" });
check("links: as they are", t && t.text === "https://a.example/1\nhttps://b.example/2", t);
const ev = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:e1@x\r\nSUMMARY:Lunch\\, Anna\r\nDTSTART:20261207T120000\r\nDTEND:20261207T130000\r\nLOCATION:Café\r\nEND:VEVENT\r\nEND:VCALENDAR";
t = S.asText({ type: "text/calendar", data: ev, label: "" });
check("an event: title, when and where", t && t.title === "Lunch, Anna" && t.text === "Lunch, Anna\n2026-12-07 12:00–13:00\nCafé", t);
const day = "BEGIN:VEVENT\nUID:d1\nSUMMARY:Holiday\nDTSTART;VALUE=DATE:20261224\nEND:VEVENT";
t = S.asText({ type: "text/calendar", data: day });
check("a whole-day event: only its day", t && t.text === "Holiday\n2026-12-24", t);

// 2. nothing to say: refused
check("a trip has no text", S.asText({ type: "application/gpx+xml", data: "<gpx/>" }) === null);
check("a broken event: none", S.asText({ type: "text/calendar", data: "BEGIN:VEVENT\nSUMMARY:x\nEND:VEVENT" }) === null);
check("an empty text: none", S.asText({ type: "text/plain", data: "  " }) === null);
check("not a place: none", S.asText({ type: "geo", data: "javascript:alert(1)" }) === null);

// 3. mailto
check("mailto: empty", S.mailto(null) === "mailto:");
check("mailto: subject and body encoded", S.mailto({ subject: "Lunch & more", body: "a\nb?c=d" }) === "mailto:?subject=Lunch%20%26%20more&body=a%0Ab%3Fc%3Dd", S.mailto({ subject: "Lunch & more", body: "a\nb?c=d" }));
check("mailto: no header can be slipped in", !/[?&](to|cc|bcc)=/i.test(S.mailto({ subject: "x&bcc=evil@example.com", body: "&to=a@b" })));

if (bad) { console.log(`${bad} failed`); process.exit(1) }
console.log("all passed");
