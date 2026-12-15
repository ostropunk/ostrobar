pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland

// The on-screen indicator: a level (volume, brightness) shown for a moment over everything, for when
// the bar can't be seen (a fullscreen window over it, a monitor without one), so a key's change is
// still seen. On the focused monitor, at the bar's edge. Where the bar is in view, its pill shows the
// level already and nothing pops up.
//   OnScreenIndicator.show(Theme.icon("volumeMid"), 0.45, "45 %")          a level, 0…1 (over 1: shown full)
//   OnScreenIndicator.show(Theme.icon("volumeMute"), 0.45, Language.t("bar.muted"), true)    off: the bar dimmed
Singleton {
    id: root

    // whether the bar can't be seen on this monitor (a fullscreen window over it, or no bar there)
    function barHidden(screen) {
        const m = Hyprland.monitors.values.find(x => x.name === screen);
        return Config.wantsBar(screen) === false || (m?.activeWorkspace?.hasFullscreen ?? false);
    }
    readonly property string focusedScreen: Hyprland.focusedMonitor?.name ?? ""

    property string icon: ""
    property real level: 0
    property string text: ""
    property bool off: false
    property bool shown: false
    // show it, only where the bar is hidden; true when it was shown
    function show(icon, level, text, off) {
        if (!barHidden(focusedScreen)) return false;
        root.icon = icon; root.level = level; root.text = text; root.off = off ?? false;
        shown = true;
        hideTimer.restart();
        return true;
    }
    Timer { id: hideTimer; interval: 1500; onTriggered: root.shown = false }

    PanelWindow {
        id: win
        screen: Quickshell.screens.find(s => s.name === root.focusedScreen) ?? Quickshell.screens[0]
        visible: root.shown
        WlrLayershell.layer: WlrLayer.Overlay          // over fullscreen windows
        WlrLayershell.namespace: "ostrobar-osd"
        WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
        exclusionMode: ExclusionMode.Ignore
        readonly property bool below: Config.edgeOf(root.focusedScreen) === "bottom"
        anchors { top: !below; bottom: below }
        margins { top: Theme.px(24); bottom: Theme.px(24) }
        implicitWidth: Theme.px(260); implicitHeight: Theme.px(48)
        color: "transparent"
        mask: Region {}                                 // clicks go through to what's under it

        Rectangle {
            anchors.fill: parent
            radius: Theme.cardRadius
            color: Theme.bgSolid
            border.width: 1; border.color: Theme.border
            Accessible.role: Accessible.StaticText
            Accessible.name: root.text
            Glyph {
                id: ic
                x: Theme.px(16); anchors.verticalCenter: parent.verticalCenter
                text: root.icon
                color: root.off ? Theme.textDim : Theme.text
                font.pixelSize: Theme.px(18)
            }
            Rectangle {     // the level
                id: track
                x: Theme.px(48); anchors.verticalCenter: parent.verticalCenter
                width: parent.width - x - label.implicitWidth - Theme.px(32); height: Theme.px(6); radius: height / 2
                color: Theme.bgHigh
                Rectangle {
                    width: parent.width * Math.max(0, Math.min(1, root.level)); height: parent.height; radius: parent.radius
                    color: root.off ? Theme.textFaint : Theme.accent
                    Behavior on width { NumberAnimation { duration: Theme.ms(90) } }
                }
            }
            Glyph {
                id: label
                anchors.right: parent.right; anchors.rightMargin: Theme.px(16)
                anchors.verticalCenter: parent.verticalCenter
                text: root.text
                color: root.off ? Theme.textDim : Theme.text
            }
        }
    }
}
