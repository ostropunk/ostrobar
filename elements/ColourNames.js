.pragma library
// A colour's everyday name: what most people would call it, as a key to translate (bar.colour.<key>:
// "light_green", "dark_grey"). For whoever can't tell it by eye, and for a screen reader.
//     keyOf({ l, c, h })      an OKLCH colour (ThemeMaker.rgbToOklch): lightness 0–1, chroma, hue 0–360
// Words of our own, not a list of names (Pantone's and Copic's belong to them). Where one colour ends and
// the next begins is set after the xkcd colour survey (xkcd.com/color/rgb.txt, CC0): what people called
// the colours they were shown. tests/colournames_test.js measures it against a sample of those.
var HUES = ["red", "orange", "brown", "yellow", "green", "turquoise", "blue", "purple", "pink"]
// below `dark` it's "dark …", above `light` "light …", under `dull` chroma "greyish …"
var WORDS = {
    red: { dark: 0.47, light: 0.66, dull: 0.09 },
    orange: { dark: 0, light: 0.78, dull: 0 },
    brown: { dark: 0.37, light: 0.63, dull: 0 },
    yellow: { dark: 0.78, light: 0.972, dull: 0 },
    green: { dark: 0.50, light: 0.86, dull: 0.065 },
    turquoise: { dark: 0.50, light: 0.91, dull: 0.05 },
    blue: { dark: 0.39, light: 0.76, dull: 0.06 },
    purple: { dark: 0.37, light: 0.69, dull: 0.065 },
    pink: { dark: 0.60, light: 0.82, dull: 0.06 }
}
function hueOf(l, c, h) {
    if (h >= 338 || h < 12) return l > 0.5 ? "pink" : h >= 338 && h < 350 ? "purple" : "red";
    if (h < 38) return l > 0.74 || (h < 18 && l > 0.64) ? "pink" : "red";
    if (h < 100 && (l < 0.62 || c < 0.095) && l < 0.92) return "brown";
    if (h < 78) return "orange";
    if (h < 116) return "yellow";
    if (h < 168) return "green";
    if (h < 212) return "turquoise";
    if (h < 287) return "blue";
    return "purple";
}
function keyOf(o) {
    if (o.l < 0.17 || (o.l < 0.24 && o.c < 0.03)) return "black";
    if (o.l > 0.965 && o.c < 0.02) return "white";
    if (o.c < 0.025) return o.l > 0.80 ? "light_grey" : o.l < 0.45 ? "dark_grey" : "grey";
    var hue = hueOf(o.l, o.c, o.h), w = WORDS[hue];
    return (o.l < w.dark ? "dark_" : o.l > w.light ? "light_" : o.c < w.dull ? "greyish_" : "") + hue;
}
// every key there is (tests, the translations)
function keys() {
    var out = ["black", "dark_grey", "grey", "light_grey", "white"];
    HUES.forEach(function (h) {
        ["", "light_", "dark_", "greyish_"].forEach(function (m) {
            if ((m === "dark_" && !WORDS[h].dark) || (m === "greyish_" && !WORDS[h].dull)) return;
            out.push(m + h);
        });
    });
    return out;
}
