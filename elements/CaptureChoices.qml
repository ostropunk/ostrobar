import QtQuick
import qs.elements

// What screen captures leave out (config "captures", Captures.qml): two switches, and the capture
// plugin's state under them (an install button while it's missing). All settings → Captures and
// the capture card show it.
CardList {
    id: root
    spacing: Theme.space(1)
    property int chipHeight: Theme.px(24)

    CardFlow {      // (wraps in a narrow card)
        width: root.width
        spacing: Theme.space(1.5)
        Chip { height: root.chipHeight; text: L.t("No bar in captures"); selected: !Captures.bar; accent: Theme.accent
               onClicked: Captures.setNoBar(!selected) }
        Chip { height: root.chipHeight; text: L.t("No notifications in captures"); selected: !Config.captureNotifications; accent: Theme.accent
               onClicked: Captures.setNoNotifications(!selected) }
    }
    Info {
        visible: Captures.leavesOut
        text: L.t("Screen recordings then go through the screen picker: choose the screen (\"Remember\" skips it next time).")
    }
    Info {
        visible: Captures.plugin === "loaded"
        text: "✓ " + L.t("The capture plugin is loaded: what's left out isn't painted black.")
    }
    Info {
        visible: Captures.plugin !== "loaded" && Captures.plugin !== ""
        color: Captures.leavesOut ? Theme.warning : Theme.textFaint
        text: L.t("Without the capture plugin, what's left out is painted black.")
    }
    CardRow {
        visible: Captures.plugin !== "loaded" && Captures.plugin !== ""
        Chip { toggles: false; height: root.chipHeight; text: L.t("Install the capture plugin…")
               onClicked: Installs.setUpCapture() }
    }

    component Info: Text {      // a stop of its own, so it's read too
        readonly property bool navStop: visible && text !== ""
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.StaticText
        Accessible.name: text
        Accessible.ignored: !visible
        width: root.width; wrapMode: Text.Wrap
        color: Theme.textFaint
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
}
