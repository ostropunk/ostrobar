.pragma library
// A whole theme's colours from one colour: what ⚙ → Theme's editor makes (SettingsPill, ThemeEditor.qml).
// Worked out in OKLCH (lightness, chroma, hue as the eye sees them), then held to two rules:
// - readable: text at least 7:1 against the background, the softer texts and the accent 4.5:1, the
//   faintest text and the hues 3:1 (WCAG contrast, against bgRaised: rows and fields, the harder one);
// - told apart by brightness, not only by hue (red-green colour blindness is common): error, success and
//   warning differ in lightness by APART at least, and the accent from the highlight.
// make({ base: "#83c092", harmony: "complementary", light: false, set: false, pins: { error: "#ff0000" } }) → { colors: { bg, text, …, accent,
// error, … }, checks: { text, soft, faint, accent, apart, ok } }: every colour a theme's "colors" has
// (docs/reference/theme-files.md), as #rrggbb. tests/thememaker_test.js runs it on many colours.
// "pins": colours set by hand (the editor's dots): taken as they are, over what's worked out, and what
// follows from them follows them (a red set by hand is the error colour too, unless that's set as well;
// the text on the accent is the background). The checks then say how readable they came out.

var APART = 0.1             // the least OKLab lightness between colours told apart by meaning
var HARMONIES = ["complementary", "analogous", "triadic", "split", "monochrome", "chord", "chordMirror"]
// "chord": H. G. Maratta's colour chord (Denman Ross, The Painter's Palette, 1919, p. viii): on a circle
// of 12 hues, intervals counted as in music (both ends: a "fifth" is 4 steps, red to yellow), the hues
// a fourth, a fifth and a sixth apart (3 + 4 + 5 steps, round to the start): from red, orange-yellow and
// green-blue, a triad "with a complementary balance". "chordMirror" the other way round. Counted on
// Ross's own circle (PAINTER), not on even steps of hue: its balance is that circle's.
// "monochrome": one hue, after Ostwald's colour solid (Egbert Jacobson's Color Harmony Manual, 1942): the
// accent, the highlight and the hover all the base's hue, told apart by how much white or black is in
// them, i.e. by lightness (and the colourfulness that goes with it), never by hue
// "set" (a set palette, as Robert Henri's students laid theirs out after Maratta, Ross's book again): the
// named hues no longer where they are on every theme but pulled into the theme's own: each moved
// SET_PULL of the way to the nearest of the harmony's three hues, counted on the painter's circle;
// error, success and warning only SET_KEEP of it, so red still reads as red. They stay apart by
// lightness as before: that, not the hue, is what tells them apart.
var SET_PULL = 0.5, SET_KEEP = 0.25
// the named hues, by their OKLCH hue angle
var HUES = { red: 25, orange: 55, yellow: 95, green: 145, aqua: 190, blue: 250, purple: 310 }

function clamp(v, lo, hi) { return Math.max(lo, Math.min(hi, v)) }

// Ross's painter's circle of 12 hues (The Painter's Palette): red, red-orange, orange, orange-yellow,
// yellow, yellow-green, green, green-blue, blue, blue-violet, violet, violet-red, as OKLCH hue angles.
// Uneven, as a painter's is: the warm hues close together, green to blue wide, red opposite green.
// The six named ones are HUES above; the six between them are our own placing, halfway.
var PAINTER = [25, 40, 55, 75, 95, 120, 145, 197.5, 250, 280, 310, 347.5]
// a hue angle → its place on that circle (0 red … 12 red again, fractions between), and back
function toPainter(h) {
    h = ((h % 360) + 360) % 360;
    for (var i = 0; i < 12; i++) {
        var a = PAINTER[i], b = i < 11 ? PAINTER[i + 1] : PAINTER[0] + 360;
        var x = h < a ? h + 360 : h;
        if (x >= a && x < b) return i + (x - a) / (b - a);
    }
    return 0;
}
function fromPainter(p) {
    p = ((p % 12) + 12) % 12;
    var i = Math.floor(p), f = p - i;
    var a = PAINTER[i], b = i < 11 ? PAINTER[i + 1] : PAINTER[0] + 360;
    return (a + f * (b - a)) % 360;
}

// ── sRGB ⇄ OKLab ⇄ OKLCH (Björn Ottosson's OKLab) ──
function toLinear(c) { return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4) }
function fromLinear(c) { return c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055 }
function hexToRgb(hex) {
    var m = /^#?([0-9a-fA-F]{6})$/.exec(String(hex).trim());
    if (!m) return null;
    var n = parseInt(m[1], 16);
    return [(n >> 16 & 255) / 255, (n >> 8 & 255) / 255, (n & 255) / 255];
}
function rgbToHex(rgb) {
    return "#" + rgb.map(function (c) { return Math.round(clamp(c, 0, 1) * 255).toString(16).padStart(2, "0") }).join("");
}
function rgbToOklch(rgb) {
    var r = toLinear(rgb[0]), g = toLinear(rgb[1]), b = toLinear(rgb[2]);
    var l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    var m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    var s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    var L = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    var A = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    var B = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    var h = Math.atan2(B, A) * 180 / Math.PI;
    return { l: L, c: Math.sqrt(A * A + B * B), h: h < 0 ? h + 360 : h };
}
function oklchToRgbRaw(L, C, H) {
    var A = C * Math.cos(H * Math.PI / 180), B = C * Math.sin(H * Math.PI / 180);
    var l = Math.pow(L + 0.3963377774 * A + 0.2158037573 * B, 3);
    var m = Math.pow(L - 0.1055613458 * A - 0.0638541728 * B, 3);
    var s = Math.pow(L - 0.0894841775 * A - 1.2914855480 * B, 3);
    return [fromLinear(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
            fromLinear(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
            fromLinear(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)];
}
function inGamut(rgb) { return rgb.every(function (c) { return c >= -0.0005 && c <= 1.0005 }) }
// a colour of that lightness and hue the screen can show: the chroma lowered until it fits
function oklch(L, C, H) {
    L = clamp(L, 0, 1);
    var rgb = oklchToRgbRaw(L, C, H);
    if (inGamut(rgb)) return rgbToHex(rgb);
    var lo = 0, hi = C;
    for (var i = 0; i < 20; i++) {
        var mid = (lo + hi) / 2;
        if (inGamut(oklchToRgbRaw(L, mid, H))) lo = mid; else hi = mid;
    }
    return rgbToHex(oklchToRgbRaw(L, lo, H));
}
// ── HSV, as the colour picker's square has it (pills/settings/ColourSquare.qml): h 0–360, s and v 0–1 ──
function rgbToHsv(rgb) {
    var r = rgb[0], g = rgb[1], b = rgb[2], max = Math.max(r, g, b), d = max - Math.min(r, g, b);
    var h = d === 0 ? 0 : max === r ? (g - b) / d : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return { h: (h * 60 + 360) % 360, s: max === 0 ? 0 : d / max, v: max };
}
function hsvToRgb(h, s, v) {
    var f = function (n) { var k = (n + h / 60) % 6; return v - v * s * Math.max(0, Math.min(k, 4 - k, 1)) };
    return [f(5), f(3), f(1)];
}
function lightness(hex) { return rgbToOklch(hexToRgb(hex)).l }

// ── WCAG contrast ──
function luminance(hex) {
    var c = hexToRgb(hex).map(toLinear);
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
}
function contrast(a, b) {
    var x = luminance(a), y = luminance(b);
    return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}
// the colour at lightness L, moved away from the background (lighter on a dark theme, darker on a
// light one) until it reaches `min` against `against`
function readable(L, C, H, against, min, light) {
    var step = light ? -0.01 : 0.01;
    var hex = oklch(L, C, H);
    for (var i = 0; i < 100 && contrast(hex, against) < min; i++) {
        L = clamp(L + step, 0, 1);
        hex = oklch(L, C, H);
        if (L === 0 || L === 1) break;
    }
    return hex;
}
// `hex` moved away from the background until it's at least APART in lightness from each of `others`
function apart(hex, others, light) {
    var o = rgbToOklch(hexToRgb(hex));
    var L = o.l;
    for (var i = 0; i < 100 && others.some(function (x) { return Math.abs(L - lightness(x)) < APART }); i++)
        L = clamp(L + (light ? -0.01 : 0.01), 0, 1);
    return oklch(L, o.c, o.h);
}

// the harmony's hues: the base's, then two more
function harmonyHues(h, harmony) {
    var turn = function (d) { return (h + d + 360) % 360 };
    switch (harmony) {
    case "analogous": return [h, turn(30), turn(-30)];
    case "triadic": return [h, turn(120), turn(240)];
    case "split": return [h, turn(150), turn(210)];
    case "monochrome": return [h, h, h];
    case "chord": return [h, fromPainter(toPainter(h) + 3), fromPainter(toPainter(h) + 7)];        // a fourth, then a fifth
    case "chordMirror": return [h, fromPainter(toPainter(h) - 3), fromPainter(toPainter(h) - 7)];
    default: return [h, turn(180), turn(180)];       // complementary
    }
}

// hue h moved `part` of the way to the nearest of `hues`, on the painter's circle
function pulled(h, hues, part) {
    var p = toPainter(h), best = 0;
    hues.forEach(function (x, i) {
        var d = ((toPainter(x) - p + 18) % 12) - 6;
        if (i === 0 || Math.abs(d) < Math.abs(best)) best = d;
    });
    return fromPainter(p + best * part);
}

function make(opts) {
    var rgb = hexToRgb(opts.base) || hexToRgb("#83c092");
    var light = !!opts.light;
    var base = rgbToOklch(rgb);
    var H = base.h, hues = harmonyHues(H, HARMONIES.indexOf(opts.harmony) >= 0 ? opts.harmony : "complementary");
    var chroma = clamp(base.c, 0.04, 0.16);              // how colourful: the base's, within reason
    var tint = clamp(0.01 + base.c * 0.12, 0.01, 0.03);   // backgrounds and texts: a breath of the base
    var hue = function (name, keep) { return opts.set ? pulled(HUES[name], hues, keep ? SET_KEEP : SET_PULL) : HUES[name] };
    var c = {};
    // backgrounds: dark ones lighter as they rise, light ones darker
    var bgs = light ? [0.97, 0.935, 0.90, 0.86, 0.82] : [0.28, 0.31, 0.35, 0.39, 0.43];     // (Everforest's bg: 0.31)
    ["bg", "bgRaised", "bgHigh", "border", "bgSelect"].forEach(function (k, i) { c[k] = oklch(bgs[i], tint, H) });
    var against = c.bgRaised;
    // texts, strongest to faintest
    var texts = light ? [0.25, 0.38, 0.45, 0.55] : [0.92, 0.82, 0.74, 0.64];
    var mins = [7, 4.5, 4.5, 3];
    ["text", "textSoft", "textDim", "textFaint"].forEach(function (k, i) { c[k] = readable(texts[i], tint, H, against, mins[i], light) });
    // the named hues, as colourful as the base
    var hueL = light ? 0.52 : 0.74;
    for (var name in HUES) c[name] = readable(hueL, Math.min(chroma, 0.15), hue(name), against, 3, light);
    // error, success and warning apart by brightness: on a dark theme red darkest, yellow lightest;
    // on a light one the other way round
    var order = light ? { red: 0.60, green: 0.48, yellow: 0.38 } : { red: 0.64, green: 0.76, yellow: 0.88 };
    c.red = readable(order.red, Math.min(chroma + 0.03, 0.17), hue("red", true), against, 3, light);
    c.green = apart(readable(order.green, Math.min(chroma, 0.15), hue("green", true), against, 3, light), [c.red], light);
    c.yellow = apart(readable(order.yellow, Math.min(chroma, 0.15), hue("yellow", true), against, 3, light), [c.red, c.green], light);
    c.error = c.red; c.success = c.green; c.warning = c.yellow;
    // the accent: the base's own hue; the highlight: the harmony's next, apart from the accent
    c.accent = readable(light ? 0.50 : 0.76, chroma, hues[0], against, 4.5, light);
    var mono = opts.harmony === "monochrome";
    // (one hue: the highlight a tint of the accent on a dark theme, paler, more white in it; a shade on a
    // light one, deeper, more black: colourfulness falls with it, as in Ostwald's series)
    c.highlight = mono ? apart(readable(light ? 0.38 : 0.88, chroma * 0.6, H, against, 3, light), [c.accent], light)
                       : apart(readable(light ? 0.50 : 0.76, chroma, hues[1], against, 3, light), [c.accent], light);
    c.textOnAccent = c.bg;
    // the workspaces and states: focused / urgent / muted as backgrounds under the text
    c.buttonText = c.text;
    c.buttonHover = mono ? apart(readable(light ? 0.44 : 0.82, chroma * 0.8, H, against, 3, light), [c.accent], light)
                         : readable(light ? 0.50 : 0.80, chroma, hues[2], against, 3, light);
    // (each moved away from the text until it reads 4.5:1 on it: darker on a dark theme, paler on a light one)
    c.focused = readable(light ? 0.85 : 0.45, 0.05, H, c.text, 4.5, !light);
    c.urgent = readable(light ? 0.85 : 0.50, mono ? 0.14 : 0.10, hues[1], c.text, 4.5, !light);  // (one hue: the most colourful)
    c.muted = readable(light ? 0.86 : 0.45, 0.06, hue("blue"), c.text, 4.5, !light);
    var pins = opts.pins || {};
    for (var k in pins) if (c[k] !== undefined && /^#[0-9a-f]{6}$/i.test(pins[k])) c[k] = pins[k].toLowerCase();
    var follows = { error: "red", success: "green", warning: "yellow", textOnAccent: "bg", buttonText: "text" };
    for (var f in follows) if (!pinned(pins, f) && pinned(pins, follows[f])) c[f] = c[follows[f]];
    return { colors: c, checks: checks(c) };
}

function pinned(pins, k) { return /^#[0-9a-f]{6}$/i.test(pins[k] || "") }

// how readable and how far apart: what the editor shows under the colours
function checks(c) {
    var r = function (k) { return Math.round(contrast(c[k], c.bgRaised) * 10) / 10 };
    var L = function (k) { return lightness(c[k]) };
    var gap = Math.min(Math.abs(L("error") - L("success")), Math.abs(L("success") - L("warning")), Math.abs(L("error") - L("warning")));
    var out = { text: r("text"), soft: r("textSoft"), faint: r("textFaint"), accent: r("accent"),
                apart: Math.round(gap * 100) / 100 };
    out.ok = out.text >= 7 && out.soft >= 4.5 && out.faint >= 3 && out.accent >= 4.5 && gap >= APART - 0.005;
    return out;
}
