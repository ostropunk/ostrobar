pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Your own pills, from ~/.config/ostrobar/pills/<name>/: scripts/userpills.py links each into
// pills/ and writes userpills/Imports.qml, which Quickshell needs to find them (docs/how-to/make-a-pill.md).
// Run at start and every 10 s: a pill folder added, removed or renamed shows up
// within that; when the list changes, the rewritten import file makes the bar reload. What's
// wrong (a name the bar has already, no <Name>Pill.qml) goes to the load check's ⚠ (Config.problems).
Singleton {
    id: root

    property var pills: []          // the names linked in
    property var problems: []       // [{ text, args, file }]

    Process {
        id: scan
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/userpills.py")]
        stdout: StdioCollector {
            onStreamFinished: {
                try {
                    const r = JSON.parse(text);
                    root.pills = r.pills ?? [];
                    root.problems = r.problems ?? [];
                } catch (e) { console.warn("userpills.py:", e, text.slice(0, 200)) }
            }
        }
        stderr: StdioCollector { onStreamFinished: if (text.trim()) console.warn("userpills.py:", text.trim()) }
    }
    Timer {
        interval: 10000; repeat: true; running: true; triggeredOnStart: true
        onTriggered: if (!scan.running) scan.running = true
    }
}
