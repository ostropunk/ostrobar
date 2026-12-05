// Tests for pills/clock/Alarm.qml's sameAlarm(): which alarm adding one would make again, so an event
// sent to the alarm twice (the calendar's "Event to…") gives the alarm already set, not a second one.
//   node tests/alarm_test.js      (exit 1 on a failure)
// The function is taken out of Alarm.qml as it is and run here as plain JavaScript.
const fs = require("fs");
const path = require("path");

const src = fs.readFileSync(path.join(__dirname, "..", "pills/clock/Alarm.qml"), "utf8");
const start = src.indexOf("    function sameAlarm(");
if (start < 0) throw new Error("no function sameAlarm in Alarm.qml");
const sameAlarm = new Function(src.slice(start, src.indexOf("\n    }\n", start) + 6) + "return sameAlarm;")();

let bad = 0;
function check(name, ok) { console.log(`${ok ? "ok  " : "FAIL"} ${name}`); if (!ok) bad++; }
const at = Date.UTC(2026, 11, 24, 14, 30);
const event = { hour: 15, minute: 30, daily: false, label: "Dentist", ringAt: at };
const plain = { hour: 7, minute: 0, daily: true, label: "", ringAt: 0 };

check("the same event again: the alarm already set", sameAlarm(event, 15, 30, false, "Dentist", at));
check("another event at the same time: a new alarm", !sameAlarm(event, 15, 30, false, "Lunch", at));
check("the same title another day: a new alarm", !sameAlarm(event, 15, 30, false, "Dentist", at + 86400000));
check("a labelled alarm without an exact moment: a new one", !sameAlarm(event, 15, 30, false, "Dentist", 0));
check("a daily labelled alarm never merges", !sameAlarm(event, 15, 30, true, "Dentist", at));
check("an unlabelled alarm at the same time: that one", sameAlarm(plain, 7, 0, false, "", 0));
check("an unlabelled alarm doesn't take a labelled one", !sameAlarm(event, 15, 30, false, "", 0));
check("another time: no", !sameAlarm(plain, 7, 1, false, "", 0));
process.exit(bad ? 1 : 0);
