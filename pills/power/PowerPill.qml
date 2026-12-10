import QtQuick
import Quickshell
import qs.elements

// Power, as a pill for any PillBox, in the same style as weather, Bluetooth and sound:
//   tab   : ⏻
//   hover : a card with the actions; click pins it
//   a row : suspend runs straight away; hibernate, reboot and shut down ask for a second click
//           (a hover card is easy to click by accident)
CardPill {
    id: root
    accessibleName: Language.t("power.power")      // for screen readers
    readonly property var items: [
        { icon: Theme.icon("locked"), label: "lock", cmd: ["sh", "-c", "pidof hyprlock || hyprlock"], color: Theme.aqua, confirm: false },
        { icon: Theme.icon("suspend"), label: "suspend",   cmd: ["systemctl", "suspend"],   color: Theme.blue,   confirm: false },
        { icon: Theme.icon("hibernate"), label: "hibernate", cmd: ["systemctl", "hibernate"], color: Theme.purple, confirm: true },
        { icon: Theme.icon("reboot"),                      label: "reboot",    cmd: ["systemctl", "reboot"],    color: Theme.yellow, confirm: true },
        { icon: Theme.icon("shutdown"),                           label: "shutdown",  cmd: ["systemctl", "poweroff"],  color: Theme.red,    confirm: true }
    ]
    property string armed: ""               // the action waiting for its second click
    Timer { id: disarm; interval: 3000; onTriggered: root.armed = "" }
    onOpenChanged: if (!open) armed = ""
    function run(it) {
        if (it.confirm && armed !== it.label) { armed = it.label; disarm.restart(); return }
        armed = ""; close();
        Quickshell.execDetached(it.cmd);
    }

    readonly property int rowHeight: Theme.px(40)
    peekWidth: Theme.card("XS")
    peekHeight: Theme.px(34) + items.length * rowHeight + Theme.px(10)
    tabInset: Theme.px(10)      // (as ⚙ beside it)
    tab: Glyph {
        y: Math.round((parent.height - implicitHeight) / 2)
        text: Theme.icon("power")
        color: root.open ? Theme.red : root.tabHovered ? Theme.buttonText : Theme.text
        Behavior on color { ColorAnimation { duration: Theme.ms(150) } }
    }

    peekView: Component { Item {
        width: root.peekWidth; height: root.peekHeight
        CardHeading { pill: root; text: Language.t("power.power") }   // beside the box's tabs
        CardList {   // the actions, ↑/↓ (elements/CardNavigation.js)
            x: Theme.px(8); y: Theme.px(34)
            width: parent.width - Theme.px(16)
            spacing: 0
            Repeater {
                model: root.items
                delegate: Rectangle {
                    id: prow
                    required property var modelData
                    readonly property bool armed: root.armed === modelData.label
                    width: parent.width; height: root.rowHeight; radius: Theme.px(8)
                    color: armed ? Qt.rgba(prow.modelData.color.r, prow.modelData.color.g, prow.modelData.color.b, 0.18)
                         : pm.containsMouse ? Theme.bgRaised : "transparent"
                    Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
                    Rectangle {   // the icon on a tile, like the device rows in the Bluetooth card
                        x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(28); height: Theme.px(28); radius: Theme.px(8)
                        color: Theme.bgHigh
                        Text {
                            anchors.centerIn: parent
                            text: prow.modelData.icon
                            color: prow.modelData.color
                            font.family: Theme.font; font.pixelSize: Theme.px(14)
                        }
                    }
                    Text {
                        x: Theme.px(46); anchors.verticalCenter: parent.verticalCenter
                        text: prow.armed ? Language.t("power.click_again", { action: Language.cap(Language.t("power.action." + prow.modelData.label)) })
                                         : Language.cap(Language.t("power.action." + prow.modelData.label))
                        color: prow.armed ? prow.modelData.color : Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: prow.armed
                    }
                    MouseArea {
                        id: pm
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.run(prow.modelData)
                    }
                }
            }
        }
    } }
}
