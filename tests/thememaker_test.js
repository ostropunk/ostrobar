// Tests for elements/ThemeMaker.js, the theme editor's colours from one colour:
//   node tests/thememaker_test.js      (exit 1 on a failure)
// - OKLCH round trips (a colour in, the same colour out) and contrast as WCAG counts it;
// - for 72 base colours (every 15° of hue, muted and bright, near black and near white) × every harmony ×
//   light and dark: every colour a theme needs, each #rrggbb; text 7:1, the softer texts and the accent
//   4.5:1, the faintest text and every hue 3:1 against bgRaised, text 4.5:1 on focused, urgent and muted; one hue: accent, highlight and hover the same hue, apart in lightness; error, success and warning apart in
//   brightness (red-green colour blindness), the highlight apart from the accent; light themes light;
//   each of these with the set palette too (every hue pulled to the harmony's, error still near red).
const fs = require("fs");
const path = require("path");
const src = fs.readFileSync(path.join(__dirname, "../elements/ThemeMaker.js"), "utf8").replace(".pragma library", "");
const M = new Function(src + "return { make, contrast, lightness, rgbToOklch, hexToRgb, oklch, APART, HARMONIES, harmonyHues, toPainter, fromPainter, PAINTER, pulled, HUES, rgbToHsv, hsvToRgb, rgbToHex };")();

let bad = 0;
function check(name, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok || !detail ? "" : ": " + detail}`); if (!ok) bad++; }

for (const hex of ["#83c092", "#e67e80", "#7fbbb3", "#ffb000", "#2d353b", "#fdf6e3"]) {
    const o = M.rgbToOklch(M.hexToRgb(hex));
    check(`${hex} round trip through OKLCH`, M.oklch(o.l, o.c, o.h) === hex, M.oklch(o.l, o.c, o.h));
}
check("contrast: black on white is 21:1", Math.abs(M.contrast("#000000", "#ffffff") - 21) < 0.01);
check("contrast: the same colour is 1:1", M.contrast("#83c092", "#83c092") === 1);

const KEYS = ["bg", "bgRaised", "bgHigh", "border", "bgSelect", "text", "textSoft", "textDim", "textFaint",
    "red", "orange", "yellow", "green", "aqua", "blue", "purple", "accent", "highlight", "success", "warning",
    "error", "textOnAccent", "buttonText", "buttonHover", "focused", "urgent", "muted"];
const bases = [];
for (let h = 0; h < 360; h += 15) for (const [l, c] of [[0.7, 0.15], [0.6, 0.05], [0.85, 0.08]]) bases.push(M.oklch(l, c, h));
bases.push("#000000", "#ffffff", "#808080");
const fails = {};
// Maratta's chord on Ross's painter's circle: from red, orange-yellow and green-blue (his own example);
// every hue there and back the same; from green, the mirror's first step yellow-ish (green − a fourth)
{
    const near = (a, b) => Math.abs(((a - b + 540) % 360) - 180) < 0.01;
    const r = M.harmonyHues(25, "chord");
    check("chord from red: orange-yellow and green-blue", near(r[1], M.PAINTER[3]) && near(r[2], M.PAINTER[7]), r.join(", "));
    const m = M.harmonyHues(25, "chordMirror");
    check("its mirror from red: blue-violet and yellow-green", near(m[1], M.PAINTER[9]) && near(m[2], M.PAINTER[5]), m.join(", "));
    let round = true;
    for (let h = 0; h < 360; h += 0.5) if (!near(M.fromPainter(M.toPainter(h)), h)) { round = false; check("painter's circle there and back", false, `${h}`); break }
    if (round) check("painter's circle there and back (every half degree)", true);
}
// the set palette: a hue pulled halfway to the nearest harmony hue; one already on it stays
{
    const near = (a, b) => Math.abs(((a - b + 540) % 360) - 180) < 0.01;
    check("set: blue halfway to green on the painter's circle", near(M.pulled(250, [145, 145, 145], 0.5), M.PAINTER[7]), M.pulled(250, [145], 0.5));
    check("set: a hue on a harmony hue stays", near(M.pulled(95, [30, 95, 200], 0.5), 95));
    check("set: the nearest one wins, either way round", near(M.pulled(25, [347.5, 145, 250], 0.5), M.fromPainter(11.5)), M.pulled(25, [347.5, 145, 250], 0.5));
}
// the colour picker's HSV: there and back the same colour, and the corners where a picker has them
{
    const back = h => { const o = M.rgbToHsv(M.hexToRgb(h)); return M.rgbToHex(M.hsvToRgb(o.h, o.s, o.v)) };
    const some = ["#000000", "#ffffff", "#808080", "#83c092", "#e67e80", "#010203", "#ff00ff", "#0165fc", "#fefeff"];
    check("HSV: there and back", some.every(h => back(h) === h), some.map(back).join(" "));
    check("HSV: red, green, blue at 0, 120, 240", ["#ff0000", "#00ff00", "#0000ff"].map(h => M.rgbToHsv(M.hexToRgb(h)).h).join() === "0,120,240");
    check("HSV: a grey has no strength, black no light", M.rgbToHsv([0.5, 0.5, 0.5]).s === 0 && M.rgbToHsv([0, 0, 0]).v === 0);
}
// colours set by hand: taken as they are; what follows from them follows; a bad one ignored
{
    const { colors: c } = M.make({ base: "#83c092", harmony: "triadic", pins: { red: "#FF0000", accent: "#123456", text: "nope" } });
    check("pins: a colour set by hand is taken as it is", c.red === "#ff0000" && c.accent === "#123456", `${c.red} ${c.accent}`);
    check("pins: the error colour follows the red set by hand", c.error === "#ff0000", c.error);
    check("pins: a colour not #rrggbb is left out", c.text !== "nope" && /^#[0-9a-f]{6}$/.test(c.text), c.text);
    const both = M.make({ base: "#83c092", pins: { red: "#ff0000", error: "#00ff00" } }).colors;
    check("pins: an error set by hand stays, the red set too", both.error === "#00ff00" && both.red === "#ff0000");
}
function note(what, base, detail) { (fails[what] = fails[what] || []).push(`${base} ${detail}`) }
let made = 0;
for (const base of bases) for (const harmony of M.HARMONIES) for (const light of [false, true]) for (const set of [false, true]) {
    const { colors: c, checks } = M.make({ base, harmony, light, set });
    const tag = `${harmony}/${light ? "light" : "dark"}${set ? "/set" : ""}`;
    made++;
    const missing = KEYS.filter(k => !/^#[0-9a-f]{6}$/.test(c[k] || ""));
    if (missing.length) note("every colour there, as #rrggbb", base, `${tag} ${missing}`);
    const r = k => M.contrast(c[k], c.bgRaised);
    if (r("text") < 7) note("text 7:1", base, `${tag} ${r("text").toFixed(2)}`);
    for (const k of ["textSoft", "textDim", "accent"]) if (r(k) < 4.5) note(`${k} 4.5:1`, base, `${tag} ${r(k).toFixed(2)}`);
    for (const k of ["textFaint", "red", "orange", "yellow", "green", "aqua", "blue", "purple", "highlight"])
        if (r(k) < 3) note(`${k} 3:1`, base, `${tag} ${r(k).toFixed(2)}`);
    for (const k of ["focused", "urgent", "muted"]) if (M.contrast(c.text, c[k]) < 4.5) note(`text on ${k} 4.5:1`, base, `${tag} ${M.contrast(c.text, c[k]).toFixed(2)}`);
    const L = k => M.lightness(c[k]);
    for (const [a, b] of [["error", "success"], ["success", "warning"], ["error", "warning"], ["accent", "highlight"]])
        if (Math.abs(L(a) - L(b)) < M.APART - 0.005) note(`${a} and ${b} apart in brightness`, base, `${tag} ${L(a).toFixed(2)} ${L(b).toFixed(2)}`);
    if (harmony === "monochrome") {     // one hue: accent, highlight and hover on the base's (a grey base: no hue to keep)
        const hue = k => M.rgbToOklch(M.hexToRgb(c[k])).h, chr = k => M.rgbToOklch(M.hexToRgb(c[k])).c;
        const off = k => Math.min(Math.abs(hue(k) - hue("accent")), 360 - Math.abs(hue(k) - hue("accent")));
        for (const k of ["highlight", "buttonHover"]) if (chr("accent") > 0.03 && chr(k) > 0.02 && off(k) > 12) note("one hue: accent, highlight, hover", base, `${tag} ${k} ${off(k).toFixed(0)}°`);
        if (Math.abs(L("accent") - L("buttonHover")) < M.APART - 0.005) note("one hue: hover apart from accent", base, `${tag}`);
    }
    if (set) {      // error still reads as red: at most a painter's step and a half from it
        const o = M.rgbToOklch(M.hexToRgb(c.error));
        const d = Math.abs(((M.toPainter(o.h) - M.toPainter(M.HUES.red) + 18) % 12) - 6);
        if (o.c > 0.03 && d > 1.5) note("set: error near red", base, `${tag} ${d.toFixed(2)} steps`);
    }
    if (light !== (L("bg") > 0.6)) note("a light theme has a light background, a dark one a dark", base, tag);
    if (!checks.ok) note("its own checks say ok", base, `${tag} ${JSON.stringify(checks)}`);
}
for (const what of ["every colour there, as #rrggbb", "text 7:1", "textSoft 4.5:1", "textDim 4.5:1", "accent 4.5:1",
    "textFaint 3:1", "red 3:1", "orange 3:1", "yellow 3:1", "green 3:1", "aqua 3:1", "blue 3:1", "purple 3:1", "highlight 3:1", "text on focused 4.5:1", "text on urgent 4.5:1", "text on muted 4.5:1",
    "error and success apart in brightness", "success and warning apart in brightness", "error and warning apart in brightness",
    "accent and highlight apart in brightness", "one hue: accent, highlight, hover", "one hue: hover apart from accent", "set: error near red", "a light theme has a light background, a dark one a dark", "its own checks say ok"])
    check(`${what} (${made} themes)`, !fails[what], (fails[what] || []).slice(0, 4).join("; "));
const odd = Object.keys(fails).filter(k => !k.includes(":") && !k.includes("apart") && !k.includes("there") && !k.includes("light") && !k.includes("checks") && !k.startsWith("one hue") && !k.startsWith("set:"));
check("nothing else failed", odd.length === 0, odd.join(", "));
process.exit(bad ? 1 : 0);
