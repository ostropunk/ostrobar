// Tests for pills/clock/Ringer.qml's answers (stopRinging, restart): a timer and an alarm going off
// together are both stopped (or both restarted) by one answer, not only the last one to ring.
//   node tests/ringer_test.js      (exit 1 on a failure)
// The functions are taken out of Ringer.qml as they are and run here against stand-ins for the
// timer (Countdown) and the alarm (Alarm).
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "..", "pills/clock/Ringer.qml"), "utf8");
function body(name) {
    const start = src.indexOf(`    function ${name}(`);
    if (start < 0) throw new Error(`no function ${name} in Ringer.qml`);
    return src.slice(start, src.indexOf("\n    }\n", start) + 6);
}

function world(timerRings, alarmRings, kind) {
    const Countdown = {
        finished: timerRings, running: false, restarted: false,
        dismiss() { this.finished = false },
        reset() { this.finished = false; this.running = false },
        start() { this.running = true; this.restarted = true },
    };
    const Alarm = {
        ringing: alarmRings, snoozed: false,
        stop() { this.ringing = false },
        snooze() { this.ringing = false; this.snoozed = true },
    };
    const root = { active: true, kind: kind, resumeMusic() {}, finish() { this.active = false } };
    const make = new Function("Countdown", "Alarm", "root",
        "const active = root.active, kind = root.kind, resumeMusic = () => root.resumeMusic(), finish = () => root.finish();\n" +
        body("stopRinging") + body("confirm") + body("restart") + "return { confirm, restart, stopRinging };");
    return { Countdown, Alarm, ...make(Countdown, Alarm, root) };
}

let bad = 0;
function check(name, ok) { console.log(`${ok ? "ok  " : "FAIL"} ${name}`); if (!ok) bad++; }

for (const last of ["timer", "alarm"]) {
    let w = world(true, true, last);
    w.confirm();
    check(`both ring, ${last} last: confirm stops the timer`, !w.Countdown.finished);
    check(`both ring, ${last} last: confirm stops the alarm`, !w.Alarm.ringing);

    w = world(true, true, last);
    w.stopRinging();
    check(`both ring, ${last} last: the 60 s timeout stops both`, !w.Countdown.finished && !w.Alarm.ringing);

    w = world(true, true, last);
    w.restart();
    check(`both ring, ${last} last: restart runs the timer again`, w.Countdown.restarted);
    check(`both ring, ${last} last: restart snoozes the alarm`, w.Alarm.snoozed);
}

let w = world(true, false, "timer");
w.restart();
check("only the timer: restart leaves the alarm alone", w.Countdown.restarted && !w.Alarm.snoozed);
w = world(false, true, "alarm");
w.restart();
check("only the alarm: restart doesn't start the timer", w.Alarm.snoozed && !w.Countdown.restarted);
process.exit(bad ? 1 : 0);
