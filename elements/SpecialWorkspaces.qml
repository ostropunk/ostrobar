pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// Which special workspace is shown on each monitor, for pills that light up while theirs is
// (Signal, the music client):  SpecialWorkspaces.activeSpecial[box?.window?.screen?.name ?? ""]
Singleton {
    id: root

    // which special workspace is open on each monitor: { "DP-1": "special:music", … }
    property var activeSpecial: ({})
    function setSpecial(monitor, name) {
        const m = Object.assign({}, activeSpecial);
        m[monitor] = name;
        activeSpecial = m;
    }
    Process {   // initial state
        running: true
        command: ["hyprctl", "monitors", "-j"]
        stdout: StdioCollector {
            id: monOut
            onStreamFinished: {
                try {
                    const m = {};
                    for (const mon of JSON.parse(monOut.text)) m[mon.name] = mon.specialWorkspace?.name ?? "";
                    root.activeSpecial = m;
                } catch (e) {}
            }
        }
    }

    Connections {
        target: Hyprland
        function onRawEvent(ev) {
            if (ev.name === "activespecial") {   // "special:music,DP-1" or ",DP-1"
                const i = ev.data.lastIndexOf(",");
                root.setSpecial(ev.data.slice(i + 1), ev.data.slice(0, i));
            }
        }
    }
}
