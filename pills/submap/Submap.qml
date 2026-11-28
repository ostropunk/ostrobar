pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Hyprland

// The active Hyprland submap's name ("" when there's none), for the submap box.
Singleton {
    id: root
    property string name: ""
    Connections {
        target: Hyprland
        function onRawEvent(ev) { if (ev.name === "submap") root.name = ev.data }
    }
}
