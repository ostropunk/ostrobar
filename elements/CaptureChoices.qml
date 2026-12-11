import QtQuick
import qs.elements

// What screen captures leave out (config "captures", Captures.qml): two switches, and the capture
// plugin's state under them (an install button while it's missing). All settings → Captures and
// the capture card show it.
CardList {
    id: root
    spacing: Theme.space(1)
    property int chipHeight: Theme.px(24)
    property bool chips: true       // the two as chips (the capture card); ⚙ has them as rows of its own

    CardFlow {      // (wraps in a narrow card)
        visible: root.chips
        width: root.width
        spacing: Theme.space(1.5)
        Chip { height: root.chipHeight; text: Language.t("bar.no_bar_in_captures"); selected: !Captures.bar; accent: Theme.accent
               onClicked: Captures.setNoBar(!selected) }
        Chip { height: root.chipHeight; text: Language.t("bar.no_notifications_in_captures"); selected: !Config.captureNotifications; accent: Theme.accent
               onClicked: Captures.setNoNotifications(!selected) }
    }
    Info {
        visible: Captures.leavesOut
        text: Language.t("bar.screen_recordings_then_go_through_the")
    }
    Info {
        visible: Captures.plugin === "loaded"
        text: "✓ " + Language.t("bar.the_capture_plugin_is_loaded_what")
    }
    Info {
        visible: Captures.plugin !== "loaded" && Captures.plugin !== ""
        color: Captures.leavesOut ? Theme.warning : Theme.textFaint
        text: Language.t("bar.without_the_capture_plugin_what_s")
    }
    CardRow {
        visible: Captures.plugin !== "loaded" && Captures.plugin !== ""
        Chip { toggles: false; height: root.chipHeight; text: Language.t("bar.install_the_capture_plugin")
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
