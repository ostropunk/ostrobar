// Share's "Wallpaper" receiver (bar.wallpaper, elements/Share.qml), its own code run on stand-ins for
// Config, Theme and its ledger: one picture → config.json wallpaper.pictures[the theme on now], that
// theme only, the receipt "Wallpaper for …"; several pictures or anything else → not taken; state()
// "active" while that picture is still the theme's, "gone" after; withdraw puts back what it replaced
// (or takes the entry out when there was none), and leaves a picture set since alone; the same id twice
// keeps the first one's "before". Offered only while the wallpaper follows the theme (themeApps).
//     node tests/sharewall_test.js
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "../elements/Share.qml"), "utf8");
function fn(name) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Share.qml`);
    const line = src.slice(start, src.indexOf("\n", start));
    const end = /}\s*$/.test(line) && line.split("{").length === line.split("}").length
        ? start + line.length : src.indexOf("\n    }\n", start) + 6;
    return src.slice(start, end) + "\n";
}
const code = ["pictureFiles", "wallPics", "wallSet", "wallpaperOffer"].map(fn).join("");

let bad = 0;
function check(name, ok, detail) {
    console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || detail === undefined ? "" : ": " + JSON.stringify(detail)}`);
    if (!ok) bad = 1;
}

function bar(conf) {
    const s = {
        Config: { wallpaper: conf.wallpaper ?? {}, themeApps: conf.themeApps ?? {},
                  setMembers(key, ch) { const o = Object.assign({}, this[key]); for (const k in ch) { if (ch[k] === null) delete o[k]; else o[k] = ch[k] } this[key] = o } },
        Theme: { name: "everforest/dark", scheme: "everforest", variant: "dark", theme: { name: "Everforest" } },
        Language: { t: (k, v) => k + (v ? " " + JSON.stringify(v) : "") },
        Quickshell: { execDetached: c => s.said.push(c) },
        said: [], receivers: {}, changes: 0,
        items: {},
    };
    s.wallLedger = { get items() { return s.items }, remember: (id, v) => { s.items[id] = String(v) }, find: id => s.items[id] ?? "", forget: id => { delete s.items[id] } };
    const api = new Function("s", `
        const { Config, Theme, Language, Quickshell, wallLedger } = s;
        const receivers = s.receivers;
        function accept(id, r) { receivers[id] = r; s.changes++ }
        function drop(id) { delete receivers[id]; s.changes++ }
        function changed() { s.changes++ }
        ${code}
        return { pictureFiles, wallPics, wallSet, wallpaperOffer };`)(s);
    api.wallpaperOffer();
    return Object.assign(s, api);
}
const pic = p => ({ type: "picture", data: p, label: "", from: "outside", id: "outside:" + Math.random().toString(36).slice(2) });

// the theme had a picture of yours, and others have theirs
let b = bar({ wallpaper: { pictures: { "everforest/dark": "/old.png", "nord": "/nord.png" } } });
const r = b.receivers["bar.wallpaper"];
check("offered while the wallpaper follows the theme", !!r && r.builtIn && r.types.includes("picture"));
const one = pic("file:///home/me/Pictures/a%20b.jpg");
const got = r.receive(one);
check("one picture: the theme's own entry", b.Config.wallpaper.pictures["everforest/dark"] === "/home/me/Pictures/a b.jpg", b.Config.wallpaper);
check("…the other themes' left alone", b.Config.wallpaper.pictures.nord === "/nord.png");
check("…the receipt names the theme", typeof got === "string" && got.includes("Everforest dark"), got);
check("…active", r.state(one.id) === "active");
const again = Object.assign({}, one, { data: "file:///home/me/c.png" });
r.receive(again);
check("the same id again: the new picture", b.Config.wallpaper.pictures["everforest/dark"] === "/home/me/c.png");
r.withdraw(one.id);
check("withdraw: what it replaced the first time back", b.Config.wallpaper.pictures["everforest/dark"] === "/old.png", b.Config.wallpaper);
check("…its state unknown after (forgotten)", r.state(one.id) === undefined);

const two = pic("file:///a.png\nfile:///b.png");
check("two pictures: not taken", r.receive(two) === null && b.Config.wallpaper.pictures["everforest/dark"] === "/old.png");
check("…and it says why", b.said.length === 1 && b.said[0].join(" ").includes("bar.wallpaper_one_picture"), b.said);
check("not a picture: not taken", r.receive(pic("file:///etc/passwd")) === null && r.receive(pic("https://x.org/a.png")) === null);

// no picture of yours before: withdraw takes the entry (and the empty "pictures") out
b = bar({});
const fresh = pic("file:///p.png");
b.receivers["bar.wallpaper"].receive(fresh);
check("none before: set", b.Config.wallpaper.pictures?.["everforest/dark"] === "/p.png", b.Config.wallpaper);
b.receivers["bar.wallpaper"].withdraw(fresh.id);
check("…withdraw: none again", !("pictures" in b.Config.wallpaper), b.Config.wallpaper);

// replaced since (by you, in ⚙): gone, and withdraw leaves yours alone
b = bar({});
const mine = pic("file:///p.png");
b.receivers["bar.wallpaper"].receive(mine);
b.wallSet("everforest/dark", "/yours.png");
check("replaced since: gone", b.receivers["bar.wallpaper"].state(mine.id) === "gone");
b.receivers["bar.wallpaper"].withdraw(mine.id);
check("…withdraw leaves yours", b.Config.wallpaper.pictures["everforest/dark"] === "/yours.png");

// many sent: the ledger stays small (the ones gone by the next send forgotten: at most this one and the one before)
b = bar({});
for (let i = 0; i < 5; i++) b.receivers["bar.wallpaper"].receive(pic(`file:///p${i}.png`));
check("five sent: the ledger keeps two at most, the one shown among them", Object.keys(b.items).length <= 2 && Object.values(b.items).some(v => JSON.parse(v).path === "/p4.png"), b.items);

// the wallpaper not following the theme: not offered (apply.py shows "default" then)
b = bar({ themeApps: { wallpaper: false } });
check("themeApps wallpaper off: not offered", !b.receivers["bar.wallpaper"]);
b.Config.themeApps = {}; b.wallpaperOffer();
check("…on again: offered", !!b.receivers["bar.wallpaper"]);
b.Config.themeApps = { wallpaper: false }; b.wallpaperOffer();
check("…off again: gone", !b.receivers["bar.wallpaper"]);

process.exit(bad);
