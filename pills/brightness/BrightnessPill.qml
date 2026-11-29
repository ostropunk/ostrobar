import QtQuick
import Quickshell
import qs.elements
import qs.pills.brightness

// The screen's brightness and the keyboard's light (a laptop's), shown only where there's one.
//   pill   : a sun and the screen's %; scroll = brighter / darker
//   hover  : card: a slider for the screen, one for the keyboard's light
//   keys   : `ipc call brightness up` / down / keyboardUp / keyboardDown (the installer binds the
//            brightness keys to them): a small level under the pill for a moment, on the focused monitor
CardPill {
    id: root
    accessibleName: L.t("Brightness")
    accessibleValue: Brightness.screen ? Brightness.screen.pct + " %" : ""
    shown: Brightness.any
    SeenBy { key: "brightness"; on: root.seen }     // (its backend reads it again while one is seen)
    onOpenChanged: if (open) Brightness.refresh()

    function sunIcon(p) {   // the theme's "brightness": dim, middle, bright
        const b = Theme.icon("brightness");
        if (!Array.isArray(b) || b.length < 3) return "";
        return p < 34 ? b[0] : p < 67 ? b[1] : b[2];
    }
    readonly property int screenPct: Brightness.screen?.pct ?? 0

    // ── the level after a key, for a moment: here, or on the screen where the bar is hidden ──
    property bool osd: true                 // the bar hidden: the level on the screen instead
    property string flashing: ""            // "screen" or "keyboard" while it shows
    Connections {
        target: Brightness
        function onStepped(which) {
            // where the bar can't be seen (a fullscreen window), on the screen instead (elements/Osd.qml;
            // every bar's pill asks, so a monitor without one is covered too: it's the same each time)
            const pct = (which === "keyboard" ? Brightness.keyboard?.pct : Brightness.screen?.pct) ?? 0;
            const icon = which === "keyboard" ? Theme.icon("keyboardLight") : root.sunIcon(pct);
            if (root.osd && Osd.show(icon, pct / 100, pct + " %")) return;
            if (!root.here || root.open) return;
            root.flashing = which;
            flashTimer.restart();
        }
    }
    Timer { id: flashTimer; interval: 1500; onTriggered: root.flashing = "" }

    // ───────── the pill ─────────
    readonly property int pillWidth: pillRow.implicitWidth + Theme.px(20)
    readonly property int cardWidth: Theme.card("S")
    readonly property int rowHeight: Theme.px(34)
    readonly property int cardHeight: Theme.px(44) + (Brightness.keyboard ? 2 : 1) * (rowHeight + Theme.space(1.5))
    tabInset: Theme.px(10)
    tabWidth: root.pillWidth
    peekWidth: root.cardWidth
    peekHeight: root.cardHeight

    tab: [
        Row {
            id: pillRow
            height: Theme.pillHeight
            spacing: Theme.space(1.5)
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                visible: Brightness.screen !== null
                text: root.sunIcon(root.screenPct)
                color: Theme.text
                icon: true
            }
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                text: Brightness.screen ? root.screenPct + " %" : Theme.icon("keyboardLight")
                color: Theme.text
                icon: !Brightness.screen
            }
        },
        WheelArea {   // scroll on the pill: brightness
            x: -root.tabInset; width: root.pillWidth; height: Theme.pillHeight
            z: 5
            onStep: dir => Brightness.step(Brightness.screen ? "screen" : "keyboard", dir)
        }
    ]

    // one light: its icon, its name, a slider, its %
    component LightRow: Item {
        id: lr
        property string which
        property string icon
        property string title
        readonly property int pct: (which === "keyboard" ? Brightness.keyboard?.pct : Brightness.screen?.pct) ?? 0
        readonly property string cardLayout: "row"
        implicitHeight: root.rowHeight
        Text {
            width: Theme.px(28)
            anchors.verticalCenter: parent.verticalCenter
            horizontalAlignment: Text.AlignHCenter
            text: lr.icon
            color: Theme.text
            font.family: Theme.font; font.pixelSize: Theme.px(16)
        }
        Text {
            x: Theme.px(36); width: Theme.px(100)
            anchors.verticalCenter: parent.verticalCenter
            elide: Text.ElideRight
            text: lr.title
            color: Theme.text
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
        }
        Slider {
            x: Theme.px(140); width: parent.width - x - Theme.px(48)
            anchors.verticalCenter: parent.verticalCenter
            from: lr.which === "keyboard" ? 0 : 1; to: 100; stepSize: 5
            value: lr.pct
            accessibleName: lr.title
            accessibleValue: lr.pct + " %"
            onMoved: v => Brightness.set(lr.which, v)
        }
        Text {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            width: Theme.px(44); horizontalAlignment: Text.AlignRight
            text: lr.pct + " %"
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }

    peekView: Component { Item {
        width: root.cardWidth; height: root.cardHeight
        CardHeading { pill: root; text: L.t("Brightness") }
        CardList {
            x: Theme.px(16); y: Theme.px(38)
            width: root.cardWidth - Theme.px(32)
            spacing: Theme.space(1.5)
            LightRow {
                width: parent.width
                visible: Brightness.screen !== null
                which: "screen"; icon: root.sunIcon(root.screenPct); title: L.t("Screen")
            }
            LightRow {
                width: parent.width
                visible: Brightness.keyboard !== null
                which: "keyboard"; icon: Theme.icon("keyboardLight"); title: L.t("Keyboard")
            }
        }
    } }

    // ── the level under the pill after a key ──
    popup: Rectangle {
        id: flash
        readonly property bool on: root.flashing !== ""
        readonly property int pct: (root.flashing === "keyboard" ? Brightness.keyboard?.pct : Brightness.screen?.pct) ?? 0
        width: on ? Theme.card("XS") * 2 / 3 : 0
        height: on ? Theme.pillHeight : 0
        visible: on
        radius: Theme.radius
        color: Theme.bgSolid
        border.color: Theme.bgHigh; border.width: Theme.px(1)
        // for screen readers: said as it changes ("Screen, 40 %")
        Accessible.role: Accessible.StaticText
        Accessible.name: (root.flashing === "keyboard" ? L.t("Keyboard") : L.t("Screen")) + ", " + flash.pct + " %"
        Accessible.ignored: !on
        Row {
            anchors.centerIn: parent
            spacing: Theme.space(2)
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                text: root.flashing === "keyboard" ? Theme.icon("keyboardLight") : root.sunIcon(flash.pct)
                color: Theme.text
                icon: true
            }
            Rectangle {     // the level
                anchors.verticalCenter: parent.verticalCenter
                width: flash.width * 0.5; height: Theme.px(4); radius: Theme.px(2)
                color: Theme.bgHigh
                Rectangle {
                    width: parent.width * flash.pct / 100; height: parent.height; radius: parent.radius
                    color: Theme.accent
                }
            }
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                text: flash.pct + " %"
                color: Theme.text
            }
        }
    }
}
