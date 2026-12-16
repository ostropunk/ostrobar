// Tests for elements/ColourNames.js, a colour's everyday name:
//   node tests/colournames_test.js      (exit 1 on a failure)
// - colours from the xkcd colour survey (xkcd.com/color/rgb.txt, CC0) get the name people gave them;
// - every colour gets a name there is, every name is given to some colour, and en.json has them all.
const fs = require("fs");
const path = require("path");
const load = (f, names) => new Function(fs.readFileSync(path.join(__dirname, "../elements", f), "utf8").replace(".pragma library", "") + `return { ${names} };`)();
const M = load("ThemeMaker.js", "rgbToOklch, hexToRgb"), N = load("ColourNames.js", "keyOf, keys");
const name = h => N.keyOf(M.rgbToOklch(M.hexToRgb(h)));

let bad = 0;
function check(what, ok, detail) { console.log(`${ok ? "ok  " : "FAIL"} ${what}${ok || !detail ? "" : ": " + detail}`); if (!ok) bad++; }

const people = {
    "#e50000": "red", "#f97306": "orange", "#653700": "brown", "#ffff14": "yellow", "#15b01a": "green", "#06c2ac": "turquoise",
    "#0343df": "blue", "#7e1e9c": "purple", "#ff81c0": "pink", "#929591": "grey", "#000000": "black", "#ffffff": "white",
    "#96f97b": "light_green", "#95d0fc": "light_blue", "#bf77f6": "light_purple", "#ff474c": "light_red",
    "#033500": "dark_green", "#00035b": "dark_blue", "#840000": "dark_red", "#35063e": "dark_purple",
    "#01153e": "dark_blue",         // navy
    "#e6daa6": "light_brown",       // beige
};
const off = Object.keys(people).filter(h => name(h) !== people[h]);
check("colours named as people named them", !off.length, off.map(h => `${h} ${people[h]} → ${name(h)}`).join(", "));

const all = N.keys(), given = new Set();
for (let r = 0; r < 256; r += 5) for (let g = 0; g < 256; g += 5) for (let b = 0; b < 256; b += 5) given.add(N.keyOf(M.rgbToOklch([r / 255, g / 255, b / 255])));
check("every colour gets a name there is", [...given].every(k => all.includes(k)), [...given].filter(k => !all.includes(k)).join());
check("every name is given to some colour", all.every(k => given.has(k)), all.filter(k => !given.has(k)).join());
const en = fs.readFileSync(path.join(__dirname, "../languages/en.json"), "utf8");
check("en.json has every name", all.every(k => en.includes(`"colour.${k}": `)), all.filter(k => !en.includes(`"colour.${k}": `)).join());
process.exit(bad ? 1 : 0);
