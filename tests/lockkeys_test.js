// Tests for pills/lockKey/LockKeys.qml's tick(): the keyboard lights read each second. A keyboard
// with only one of the two lights (no Num Lock light: many laptops, Apple keyboards) keeps that one
// read; looking for the lights again only while none was found.
//   node tests/lockkeys_test.js      (exit 1 on a failure)
// The function is taken out of LockKeys.qml as it is and run here against stand-ins for its files.
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "..", "pills/lockKey/LockKeys.qml"), "utf8");
const start = src.indexOf("    function tick(");
if (start < 0) throw new Error("no function tick in LockKeys.qml");
const body = src.slice(start, src.indexOf("\n    }\n", start) + 6);

function world(capsLed, numLed) {
    const w = { capsReads: 0, numReads: 0, searches: 0 };
    const env = {
        capsLed, numLed, ticks: 0,
        capsFile: { reload() { w.capsReads++ } },
        numFile: { reload() { w.numReads++ } },
        findLeds: { running: false },
    };
    // (the QML names are the singleton's own: given here as a `with` scope)
    w.tick = new Function("env", `with (env) { ${body} return tick; }`)(env);
    w.env = env;
    w.run = n => { for (let i = 0; i < n; i++) { w.tick(); if (env.findLeds.running) { w.searches++; env.findLeds.running = false } } };
    return w;
}

let bad = 0;
function check(name, ok) { console.log(`${ok ? "ok  " : "FAIL"} ${name}`); if (!ok) bad++; }

let w = world("/sys/class/leds/input3::capslock", "");
w.run(30);
check("only a Caps Lock light: it's read every second", w.capsReads === 30);
check("only a Caps Lock light: no search for the missing one", w.searches === 0);

w = world("", "/sys/class/leds/input3::numlock");
w.run(30);
check("only a Num Lock light: it's read every second", w.numReads === 30);

w = world("/sys/class/leds/input3::capslock", "/sys/class/leds/input3::numlock");
w.run(5);
check("both lights: both read", w.capsReads === 5 && w.numReads === 5 && w.searches === 0);

w = world("", "");
w.run(30);
check("no light yet (no keyboard): looked for every 10 s", w.searches === 3);
check("no light yet: nothing read", w.capsReads === 0 && w.numReads === 0);
process.exit(bad ? 1 : 0);
