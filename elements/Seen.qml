pragma Singleton
import QtQuick
import Quickshell

// Who's looking: a pill's backend is a singleton every monitor's bar shares, so it keeps polling for
// its tab while any of its pills is seen (on a bar, or open in ⋯), and rests while none is (the bar
// hid them all for room, config.json "giveWay"). A pill says so with SeenBy, a backend asks any():
//     (in the pill)    SeenBy { key: "system"; on: root.seen }
//     (in System.qml)  Timer { running: Seen.any("system"); … }
// A key per thing looked at: "system" (a pill seen on a bar), "system.card" (one of its cards open:
// SeenBy { key: "system.card"; on: root.open }). Never a count kept by hand (tests/qmljs_test.py).
// What a backend does as a service (an alarm ringing, mail arriving) doesn't ask: it always runs.
Singleton {
    id: root
    property var by: ({})               // key → the watchers seeing it now
    property int changes: 0
    function set(key, who, on) {
        const l = (by[key] ?? []).filter(w => w !== who);
        if (on) l.push(who);
        by[key] = l;
        changes++;
    }
    function any(key) { changes; return (by[key] ?? []).length > 0 }
}
