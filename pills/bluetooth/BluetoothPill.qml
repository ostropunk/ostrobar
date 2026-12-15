import QtQuick
import Quickshell
import Quickshell.Bluetooth
import qs.elements

// Bluetooth in the bar, in the same style as the music and clock widgets.
//   pill   : bluetooth symbol (+ battery % of a connected device that reports one)
//   hover  : card drops down (growing leftwards, the box stays put) with your devices:
//            type, connected state, battery, connect/disconnect, adapter on/off,
//            and a button that opens Blueman for pairing and everything else
//   click  : pins the card open until you click outside or press Esc
// blueman-applet keeps running in the background (its tray icon is hidden) so pairing
// prompts still work.
CardPill {
    id: root
    accessibleName: Language.t("bluetooth.bluetooth")      // for screen readers

    readonly property var adapter: Bluetooth.defaultAdapter
    readonly property bool powered: adapter?.enabled ?? false
    readonly property var devices: [...Bluetooth.devices.values]
        .filter(d => d.paired || d.bonded || d.connected)
        .sort((a, b) => (b.connected - a.connected) || a.name.localeCompare(b.name))
    readonly property var connectedDevices: devices.filter(d => d.connected)
    readonly property var batteryDevice: connectedDevices.find(d => d.batteryAvailable) ?? null

    function pct(d) {   // battery is 0…1 (be tolerant of 0…100 too)
        const v = d.battery;
        return Math.round(v > 1 ? v : v * 100);
    }
    function typeIcon(icon) {
        if (/headset/.test(icon)) return Theme.icon("headset");
        if (/headphone|audio/.test(icon)) return Theme.icon("headphones");
        if (/gaming|joystick/.test(icon)) return Theme.icon("gamepad");
        if (/keyboard/.test(icon)) return Theme.icon("keyboard");
        if (/mouse/.test(icon)) return Theme.icon("mouse");
        if (/phone/.test(icon)) return Theme.icon("phone");
        return Theme.icon("bluetooth");
    }
    function batteryIcon(p) {   // the theme's "battery": empty, 10 … 90 %, full
        const b = Theme.icon("battery");
        // "" for a device without a battery (p is NaN; its row is hidden but still evaluated)
        if (!Array.isArray(b) || b.length < 11 || isNaN(p)) return "";
        return p >= 95 ? b[10] : p < 5 ? b[0] : b[Math.max(1, Math.min(9, Math.floor(p / 10)))];
    }

    // ───────── state (same pattern as the other widgets) ─────────


    readonly property int pillWidth: pillRow.implicitWidth + Theme.px(20)
    readonly property int cardWidth: Theme.card("S")
    readonly property int rowHeight: Theme.px(50)
    readonly property int cardHeight: Math.min(Theme.px(34) + Math.max(1, devices.length) * rowHeight + Theme.px(10), roomHeight)

    // the widget's bounds = the open card (hover only works inside a parent's bounds)

    // ───────── the pill (CardPill in a PillBox) ─────────
    tabInset: Theme.px(10)
    tabWidth: root.pillWidth
    peekWidth: root.cardWidth
    peekHeight: root.cardHeight

    tab: TabRow {
        id: pillRow
        spacing: Theme.space(1.5)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: !root.powered ? Theme.icon("bluetoothOff") : root.connectedDevices.length > 0 ? Theme.icon("bluetoothConnected") : Theme.icon("bluetooth")
            color: !root.powered ? Theme.textFaint : root.connectedDevices.length > 0 ? Theme.blue : Theme.text
            icon: true
        }
        Glyph {
            visible: root.batteryDevice !== null
            anchors.verticalCenter: parent.verticalCenter
            text: root.batteryDevice ? Units.percent(root.pct(root.batteryDevice)) : ""
            color: root.batteryDevice && root.pct(root.batteryDevice) <= 20 ? Theme.error : Theme.text
        }
    }

    peekView: Component { Item {
        width: root.cardWidth; height: root.cardHeight
        // the keyboard (elements/CardNavigation.js): the header's buttons (in the box's top row), then the devices
        readonly property string cardLayout: "list"
        // header, in the card's top row beside the box's tabs: title, adapter on/off, open Blueman
        CardHeading { pill: root; text: "Bluetooth" }   // beside the box's tabs
        CardHeaderRow {
            pill: root
            height: Theme.px(22)
            Chip {
                anchors.verticalCenter: parent.verticalCenter
                height: Theme.px(22)
                text: root.powered ? Language.t("bluetooth.on") : Language.t("bluetooth.off")
                accessibleName: "Bluetooth"          // "Bluetooth, on" (not "on, on")
                selected: root.powered
                accent: Theme.blue
                onClicked: if (root.adapter) root.adapter.enabled = !root.powered
            }
            IconButton { hint: Language.t("bluetooth.bluetooth_settings");   // Blueman for pairing, settings, file transfer …
                anchors.verticalCenter: parent.verticalCenter
                icon: Theme.icon("settings"); size: Theme.px(22); iconSize: Theme.px(12); fg: Theme.textDim
                onClicked: { root.dismiss(); Quickshell.execDetached(["blueman-manager"]) }
            }
        }

        Text {
            visible: root.devices.length === 0
            x: Theme.px(16); y: Theme.px(44)
            text: root.powered ? Language.t("bluetooth.no_paired_devices_pair_one_in") : Language.t("bluetooth.bluetooth_is_off")
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
        }

        // more devices than a small screen holds: the rows scroll (the wheel; the keyboard keeps its row in view)
        Flickable {
            id: scroller
            x: Theme.px(8); y: Theme.px(34)
            width: parent.width - Theme.px(16)
            height: Math.min(rows.implicitHeight, root.roomHeight - y - Theme.px(10))
            contentWidth: width; contentHeight: rows.implicitHeight
            interactive: contentHeight > height
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds
            CardList {   // the devices
                id: rows
                width: scroller.width
                spacing: 0
                announcePosition: true
                Repeater {
                    model: root.devices
                    delegate: Rectangle {
                        id: row
                        required property var modelData
                        readonly property var dev: modelData
                        readonly property bool busy: dev.state === BluetoothDeviceState.Connecting
                                                   || dev.state === BluetoothDeviceState.Disconnecting
                        width: parent.width
                        height: root.rowHeight
                        radius: Theme.px(8)
                        color: rma.containsMouse ? Theme.bgRaised : "transparent"
                        MouseArea { id: rma; anchors.fill: parent; hoverEnabled: true }

                        Text {   // device type
                            x: Theme.px(10)
                            anchors.verticalCenter: parent.verticalCenter
                            text: root.typeIcon(row.dev.icon)
                            color: row.dev.connected ? Theme.blue : Theme.textFaint
                            font.family: Theme.font; font.pixelSize: Theme.px(20)
                        }
                        Text {
                            x: Theme.px(44); y: Theme.px(8)
                            width: parent.width - x - Theme.px(112)
                            elide: Text.ElideRight
                            text: row.dev.name
                            color: row.dev.connected ? Theme.text : Theme.textSoft
                            font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                        }
                        Row {
                            x: Theme.px(44); y: Theme.px(28)
                            spacing: Theme.space(1.5)
                            Text {
                                text: row.dev.state === BluetoothDeviceState.Connecting ? Language.t("bluetooth.connecting")
                                    : row.dev.state === BluetoothDeviceState.Disconnecting ? Language.t("bluetooth.disconnecting")
                                    : row.dev.connected ? Language.t("bluetooth.connected") : Language.t("bluetooth.not_connected")
                                color: row.dev.connected ? Theme.accent : Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            }
                            // battery: icon + bar + %
                            Row {
                                visible: row.dev.connected && row.dev.batteryAvailable
                                spacing: Theme.space(1)
                                anchors.verticalCenter: parent.verticalCenter
                                readonly property int p: root.pct(row.dev)
                                readonly property color c: p <= 20 ? Theme.error : p <= 40 ? Theme.warning : Theme.success
                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: root.batteryIcon(parent.p)
                                    color: parent.c
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: Theme.px(36); height: Theme.px(4); radius: Theme.px(2)
                                    color: Theme.bgHigh
                                    Rectangle { width: Math.round(parent.width * parent.parent.p / 100); height: parent.height; radius: Theme.px(2); color: parent.parent.c }
                                }
                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: Units.percent(parent.p)
                                    color: Theme.textSoft
                                    font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                                }
                            }
                        }
                        Chip {
                            toggles: false      // an action: a screen reader doesn't say on/off
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            text: row.busy ? "…" : row.dev.connected ? Language.t("bluetooth.disconnect") : Language.t("bluetooth.connect")
                            accessibleName: text + ": " + row.dev.name     // which device
                            selected: row.dev.connected
                            accent: Theme.blue
                            opacity: root.powered ? 1 : 0.4
                            onClicked: {
                                if (row.busy || !root.powered) return;
                                if (row.dev.connected) row.dev.disconnect(); else row.dev.connect();
                            }
                        }
                    }
                }
            }
        }
    } }
}
