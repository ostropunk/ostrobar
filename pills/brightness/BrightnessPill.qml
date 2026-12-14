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
    accessibleName: Language.t("brightness.brightness")
    accessibleValue: Brightness.screen ? Units.percent(Brightness.screen.pct) : ""
    shown: Brightness.any
    SeenBy { key: "brightness"; on: root.seen }     // (its backend reads it again while one is seen)
    onOpenChanged: if (open) Brightness.refresh()

    function sunIcon(p) { return Brightness.sunIcon(p) }
    readonly property int screenPct: Brightness.screen?.pct ?? 0

    // ── the level after a key, for a moment: here, or on the screen where the bar is hidden ──
    property bool osd: true                 // the bar hidden: the level on the screen instead (Brightness.qml reads it: Config.settingsOf)
    property string flashing: ""            // "screen" or "keyboard" while it shows
    Connections {
        target: Brightness
        function onStepped(which) {
            if (Brightness.osdShown) return;          // the bar can't be seen: it showed on the screen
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
        TabRow {
            id: pillRow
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
                text: Brightness.screen ? Units.percent(root.screenPct) : Theme.icon("keyboardLight")
                steadyDigits: true      // (still while you scroll it)
                color: Theme.text
                icon: !Brightness.screen
            }
        },
        TabWheel {   // scroll on the pill: brightness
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
            accessibleValue: Units.percent(lr.pct)
            onMoved: v => Brightness.set(lr.which, v)
        }
        Text {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            width: Theme.px(44); horizontalAlignment: Text.AlignRight
            text: Units.percent(lr.pct)
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }

    peekView: Component { Item {
        width: root.cardWidth; height: root.cardHeight
        CardHeading { pill: root; text: Language.t("brightness.brightness") }
        CardList {
            x: Theme.px(16); y: Theme.px(38)
            width: root.cardWidth - Theme.px(32)
            spacing: Theme.space(1.5)
            LightRow {
                width: parent.width
                visible: Brightness.screen !== null
                which: "screen"; icon: root.sunIcon(root.screenPct); title: Language.t("brightness.screen")
            }
            LightRow {
                width: parent.width
                visible: Brightness.keyboard !== null
                which: "keyboard"; icon: Theme.icon("keyboardLight"); title: Language.t("brightness.keyboard")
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
        Accessible.name: (root.flashing === "keyboard" ? Language.t("brightness.keyboard") : Language.t("brightness.screen")) + ", " + Units.percent(flash.pct)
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
                text: Units.percent(flash.pct)
                color: Theme.text
            }
        }
    }
}
