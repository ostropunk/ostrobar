pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// The pills that are there: the bar's own folders in pills/ (an install holds only the ones its
// config uses) and yours, from ~/.config/ostrobar/pills/<name>/. scripts/pillset.py links yours
// into pills/ and writes pillset/Imports.qml, which Quickshell needs to find them all
// (docs/explanation/architecture.md). Run at start and every 10 s: a pill folder added, removed or
// renamed shows up within that; when the list changes, the rewritten import file makes the bar
// reload. What's wrong with yours (a name the bar has already, no <Name>Pill.qml) goes to the load
// check's ⚠ (Config.problems).
Singleton {
    id: root

    property var present: []        // every pill folder there (the bar's own and yours)
    property var pills: []          // your own, linked in
    property var problems: []       // [{ text, args, file }]

    Process {
        id: scan
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/pillset.py")]
        stdout: StdioCollector {
            onStreamFinished: {
                try {
                    const r = JSON.parse(text);
                    root.present = r.present ?? [];
                    root.pills = r.pills ?? [];
                    root.problems = r.problems ?? [];
                } catch (e) { console.warn("pillset.py:", e, text.slice(0, 200)) }
            }
        }
        stderr: StdioCollector { onStreamFinished: if (text.trim()) console.warn("pillset.py:", text.trim()) }
    }
    Timer {
        interval: 10000; repeat: true; running: true; triggeredOnStart: true
        onTriggered: if (!scan.running) scan.running = true
    }
}
