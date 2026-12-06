import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland
import qs.elements
import qs.pills.notification

// The popup streams that aren't under the bell (Notifs.qml "streams": a "where" of their own, or
// every stream while the pill is on no bar): each in a window of its own, in its corner of its
// screen, on its own layer ("ostrobar-popups-<stream>"), so screen captures can show one stream and
// leave the others out (Captures.setLayers). Loaded by Notifs.qml only while one has popups.
Scope {
    id: root
    Variants {
        model: Notifs.placedStreams
        delegate: Scope {
            id: st
            required property string modelData
            readonly property var cards: Notifs.placedPopups.filter(n => Notifs.streamOfShown(n) === st.modelData)
            readonly property var place: Notifs.placeOf(st.modelData)
            readonly property bool bottom: place.corner.startsWith("bottom")
            readonly property bool right: place.corner.endsWith("right")
            readonly property int waiting: Notifs.moreIn(st.modelData)
            LazyLoader {
                active: st.cards.length > 0
                PanelWindow {
                    id: win
                    // "focused": the monitor that was focused when the latest one came
                    screen: Quickshell.screens.find(s => s.name === (st.place.screen === "focused" ? Notifs.popupScreen : st.place.screen))
                            ?? Quickshell.screens.find(s => s.name === Notifs.popupScreen) ?? Quickshell.screens[0]
                    WlrLayershell.namespace: "ostrobar-popups-" + st.modelData
                    WlrLayershell.layer: (Notifs.stream(st.modelData)?.overlay ?? Modes.overlay) ? WlrLayer.Overlay : WlrLayer.Top
                    WlrLayershell.keyboardFocus: st.cards.includes(Notifs.replying) ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None
                    exclusionMode: ExclusionMode.Normal      // clear of the bar (its reserved edge)
                    color: "transparent"
                    anchors { top: !st.bottom; bottom: st.bottom; left: !st.right; right: st.right }
                    margins { top: st.place.y; bottom: st.place.y; left: st.place.x; right: st.place.x }
                    implicitWidth: col.width
                    implicitHeight: Math.max(1, col.height)
                    Column {
                        id: col
                        width: Theme.px(380)
                        spacing: Theme.space(1.5)
                        Repeater {
                            // the newest nearest the corner (a ScriptModel keeps the cards that stay, and their timers)
                            model: ScriptModel { values: st.bottom ? st.cards.slice().reverse() : st.cards }
                            delegate: Loader {
                                id: card
                                required property var modelData
                                width: col.width
                                Component.onCompleted: setSource(Notifs.cardPath, { floating: true, n: card.modelData })
                            }
                        }
                        Rectangle {     // more waiting in this stream: "+N"
                            visible: st.waiting > 0
                            anchors.horizontalCenter: parent.horizontalCenter
                            height: Theme.px(18); width: moreText.implicitWidth + Theme.px(14); radius: height / 2
                            color: Theme.bgRaised
                            border.width: 1; border.color: Theme.border
                            Text {
                                id: moreText
                                anchors.centerIn: parent
                                text: "+" + st.waiting
                                color: Theme.text
                                font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
                            }
                            Accessible.role: Accessible.StaticText
                            Accessible.name: L.n({ one: "%1 more notification", other: "%1 more notifications" }, st.waiting)
                        }
                    }
                }
            }
        }
    }

}
