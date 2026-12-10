import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Services.Pipewire
import Quickshell.Widgets
import qs.elements
import qs.pills.sound

// Sound for the whole system, in the same style as the other widgets.
//   pill   : volume icon + % (scroll = volume, middle-click = mute)
//   hover  : card (growing leftwards) — output volume + device, microphone volume + device
//            with a level meter, and each app that's playing sound with its own volume
//   click  : pins it open; click outside / Esc closes
CardPill {
    id: root
    accessibleName: Language.t("sound.sound") + (recorders.length ? ", " + Language.t("sound.microphone_in_use") : "")      // for screen readers

    // ── nodes ──
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var source: Pipewire.defaultAudioSource
    function mediaClass(n) { return n.properties?.["media.class"] ?? "" }
    readonly property var sinks: Pipewire.nodes.values.filter(n => !n.isStream && mediaClass(n) === "Audio/Sink")
    readonly property var sources: Pipewire.nodes.values.filter(n => !n.isStream && mediaClass(n) === "Audio/Source")
    readonly property var apps: Pipewire.nodes.values.filter(n => n.isStream && mediaClass(n) === "Stream/Output/Audio")
    // apps using the microphone: an app's input stream, not one that listens to what's playing
    // (stream.capture.sink: a visualiser) nor a virtual one (loopbacks, filters), nor the bar's own
    function prop(n, k) { return String(n.properties?.[k] ?? "") }
    readonly property var recorders: Pipewire.nodes.values.filter(n => n.isStream && mediaClass(n) === "Stream/Input/Audio"
        && prop(n, "application.name") !== "" && prop(n, "stream.capture.sink") !== "true"
        && prop(n, "node.virtual") !== "true" && !/^(cava|quickshell)/i.test(prop(n, "application.name")))   // (the bar's own: cava, the card's level meter)
    readonly property string recorderNames: [...new Set(recorders.map(n => prop(n, "application.name")))].join(", ")
    // properties, volume and mute are only loaded for tracked nodes — and the filters above need
    // the properties, so track every node (there are only a few dozen)
    PwObjectTracker { objects: Pipewire.nodes.values }

    function label(n) { return n ? (n.nickname || n.description || n.name || "?") : "–" }
    function appName(n) { return n.properties?.["application.name"] || n.name || "?" }
    function deviceIcon(n) {
        const d = ((n?.description ?? "") + " " + (n?.name ?? "")).toLowerCase();
        if (d.includes("bluez") || /headset|evolve|buds|airpods/.test(d)) return Theme.icon("headset");
        if (d.includes("hdmi") || d.includes("displayport")) return Theme.icon("monitor");
        return Theme.icon("speaker");
    }
    function volIcon(v, muted) { return SoundOsd.volIcon(v, muted) }
    function setVol(n, v) { if (n?.audio) { n.audio.muted = false; n.audio.volume = Math.max(0, Math.min(1.5, v)) } }
    function toggleMute(n) { if (n?.audio) n.audio.muted = !n.audio.muted }

    readonly property real vol: sink?.audio?.volume ?? 0
    readonly property bool muted: sink?.audio?.muted ?? false

    // the on-screen indicator where the bar can't be seen: SoundOsd.qml (made here, it goes on without the pill)
    readonly property bool osdOn: SoundOsd.on
    property bool level: true               // the % beside the icon ("level": false: the icon alone)

    // ── state (same pattern as the other widgets) ──

    readonly property int pillWidth: pillRow.implicitWidth + Theme.px(20)
    readonly property int cardWidth: Theme.card("S")
    readonly property int cardHeight: (peek ? peek.contentHeight : Theme.px(200)) + Theme.px(42)


    // ── building blocks ──
    // volume slider: click/drag, scroll ±5 %; 0–100 % across, above 100 % shown in orange
    component Slider: Item {
        id: sl
        property var node
        property string what                 // for screen readers: whose volume ("L6max")
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Slider
        Accessible.name: `${sl.what}, ${Language.t("sound.volume")} ${sl.off ? Language.t("sound.off") : Math.round(sl.v * 100) + " %"}`
        Accessible.ignored: !visible
        readonly property real v: node?.audio?.volume ?? 0
        readonly property bool off: node?.audio?.muted ?? false
        function navAdjust(d) { root.setVol(sl.node, sl.v + d * 0.05) }   // ←/→ with the keyboard (Bar.qml)
        implicitHeight: Theme.px(18)
        Rectangle {
            id: groove
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width; height: sma.containsMouse || sma.pressed ? Theme.px(6) : Theme.px(4)
            Behavior on height { NumberAnimation { duration: Theme.ms(100) } }
            radius: height / 2
            color: Theme.bgHigh
            Rectangle {
                width: Math.min(1, sl.v) * parent.width; height: parent.height; radius: parent.radius
                color: sl.off ? Theme.textFaint : sl.v > 1 ? Theme.orange : Theme.accent
            }
        }
        Rectangle {
            visible: sma.containsMouse || sma.pressed
            width: Theme.px(11); height: Theme.px(11); radius: Theme.px(6)
            color: Theme.text
            x: Math.min(1, sl.v) * sl.width - width / 2
            anchors.verticalCenter: parent.verticalCenter
        }
        MouseArea {
            id: sma
            anchors.fill: parent; anchors.topMargin: -Theme.space(1); anchors.bottomMargin: -Theme.space(1)
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            function set(x) { root.setVol(sl.node, Math.max(0, Math.min(1, x / sl.width))) }
            onPressed: m => set(m.x)
            onPositionChanged: m => { if (pressed) set(m.x) }
        }
        WheelArea { anchors.fill: parent; onStep: dir => root.setVol(sl.node, sl.v + dir * 0.05) }
    }
    // one volume line: icon (click = mute), name, slider, %
    component VolumeRow: Item {
        id: vr
        property var node
        property string icon
        property string title
        property string subtitle
        property var monitor: null           // PwNodePeakMonitor for a level meter
        readonly property string cardLayout: "row"   // the keyboard: mute, then the slider (elements/CardNavigation.js)
        readonly property bool off: node?.audio?.muted ?? false
        implicitHeight: subtitle ? Theme.px(44) : Theme.px(34)
        Rectangle {
            id: vrIcon
            width: Theme.px(28); height: Theme.px(28); radius: Theme.px(14)
            anchors.verticalCenter: parent.verticalCenter
            color: vim.containsMouse ? Theme.bgHigh : "transparent"
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.Button
            Accessible.name: Language.t("sound.mute") + ": " + vr.title
            Accessible.checkable: true
            Accessible.checked: vr.off
            Accessible.ignored: !visible
            Accessible.onPressAction: root.toggleMute(vr.node)
            Text {
                anchors.centerIn: parent
                text: vr.icon
                color: vr.off ? Theme.error : Theme.text
                font.family: Theme.font; font.pixelSize: Theme.px(15)
            }
            MouseArea { id: vim; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: root.toggleMute(vr.node) }
        }
        Text {
            x: Theme.px(36); y: vr.subtitle ? 2 : 0
            width: Theme.px(150)
            elide: Text.ElideRight
            text: vr.title
            color: vr.off ? Theme.textFaint : Theme.text
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
            anchors.verticalCenter: vr.subtitle ? undefined : parent.verticalCenter
        }
        Text {
            visible: vr.subtitle !== ""
            x: Theme.px(36); y: Theme.px(21)
            width: Theme.px(150)
            elide: Text.ElideRight
            text: vr.subtitle
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
        }
        Slider {
            x: Theme.px(194); width: parent.width - x - Theme.px(44)
            anchors.verticalCenter: parent.verticalCenter
            node: vr.node
            what: vr.title
        }
        Rectangle {   // live level (microphone)
            visible: vr.monitor !== null
            x: Theme.px(194); width: (parent.width - x - Theme.px(44)) * Math.min(1, vr.monitor?.peak ?? 0); height: Theme.px(2); radius: Theme.px(1)
            anchors.bottom: parent.bottom; anchors.bottomMargin: vr.subtitle ? Theme.px(6) : Theme.px(4)
            color: Theme.highlight
        }
        Text {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            width: Theme.px(40); horizontalAlignment: Text.AlignRight
            text: vr.off ? Language.t("sound.off") : Math.round((vr.node?.audio?.volume ?? 0) * 100) + " %"
            color: vr.off ? Theme.error : (vr.node?.audio?.volume ?? 0) > 1 ? Theme.orange : Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    // pick a device (makes it the default)
    component DeviceRow: Rectangle {
        id: dr
        property var node
        property bool current: false
        property string icon
        signal picked
        height: Theme.px(26); radius: Theme.px(6)
        // for screen readers: the device, chosen or not (like a chip)
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Button
        Accessible.name: root.label(dr.node)
        Accessible.checkable: true
        Accessible.checked: dr.current
        Accessible.ignored: !visible
        Accessible.onPressAction: dr.picked()
        color: dr.current ? Theme.bgHigh : drm.containsMouse ? Theme.bgRaised : "transparent"
        Text {
            x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
            text: (dr.current ? Theme.icon("current") + " " : "   ") + dr.icon + "  " + root.label(dr.node)
            color: dr.current ? Theme.accent : Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
            width: parent.width - Theme.px(20); elide: Text.ElideRight
        }
        MouseArea { id: drm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: dr.picked() }
    }

    PwNodePeakMonitor { id: micLevel; node: root.source; enabled: root.open && root.source !== null }

    // ───────── the pill (CardPill in a PillBox) ─────────
    tabInset: Theme.px(10)
    tabWidth: root.pillWidth
    peekWidth: root.cardWidth
    peekHeight: root.cardHeight
    tabColor: root.muted ? Theme.muted : "transparent"   // muted: the closed pill tinted
    // empty space: left pins open / closes, middle mutes
    acceptedButtons: Qt.LeftButton | Qt.MiddleButton
    onClicked: m => { if (m.button === Qt.MiddleButton) { root.toggleMute(root.sink); m.accepted = true } }
    onCardClicked: m => { if (m.button === Qt.MiddleButton) { root.toggleMute(root.sink); m.accepted = true } }

    tab: [
        TabRow {
            id: pillRow
            spacing: Theme.space(1.5)
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                text: root.deviceIcon(root.sink) === Theme.icon("headset") && !root.muted ? Theme.icon("headset") : root.volIcon(root.vol, root.muted)
                color: Theme.text
                icon: true
            }
            Glyph {     // an app is using the microphone: a red mic, while it does
                visible: root.recorders.length > 0
                anchors.verticalCenter: parent.verticalCenter
                text: Theme.icon("mic")
                color: Theme.error
                icon: true
            }
            Glyph {     // the level ("level": false: the icon alone, e.g. in game mode)
                visible: root.level
                anchors.verticalCenter: parent.verticalCenter
                text: root.muted ? "0 %" : Math.round(root.vol * 100) + " %"
                steadyDigits: true      // (still while you scroll it)
                color: Theme.text
            }
        },
        TabWheel {   // scroll on the pill: volume
            onStep: dir => root.setVol(root.sink, root.vol + dir * 0.05)
        }
    ]

    peekView: Component { Item {
        readonly property real contentHeight: scroller.height     // (the pill's size from it)
        width: root.cardWidth; height: root.cardHeight
        // output: its heading in the card's top row, beside the box's tabs
        CardHeading { pill: root; text: Language.t("sound.output") }   // beside the box's tabs
        // taller than a small screen (many apps playing): the list scrolls (the wheel; the keyboard keeps its row in view)
        Flickable {
            id: scroller
            x: Theme.px(16); y: Theme.px(34)
            width: root.cardWidth - Theme.px(32)
            height: Math.min(content.implicitHeight, root.roomHeight - y - Theme.px(8))
            contentWidth: width; contentHeight: content.implicitHeight
            interactive: contentHeight > height
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds
            CardList {   // output, input, apps, ↑/↓ (elements/CardNavigation.js)
                id: content
                width: scroller.width
                spacing: Theme.space(1.5)

                VolumeRow {
                    width: parent.width
                    node: root.sink
                    icon: root.volIcon(root.sink?.audio?.volume ?? 0, root.sink?.audio?.muted ?? false)
                    title: root.label(root.sink)
                }
                CardList {   // the devices
                    width: parent.width
                    spacing: 0
                    visible: root.sinks.length > 1
                    Repeater {
                        model: root.sinks
                        delegate: DeviceRow {
                            required property var modelData
                            width: parent.width
                            node: modelData
                            icon: root.deviceIcon(modelData)
                            current: modelData === root.sink
                            onPicked: Pipewire.preferredDefaultAudioSink = modelData
                        }
                    }
                }

                Item { width: Theme.px(1); height: Theme.px(4) }
                Rectangle { width: parent.width; height: Theme.px(1); color: Theme.bgHigh }

                // input
                Heading { text: Language.t("sound.input") }
                Text {      // who's using the microphone now
                    visible: root.recorders.length > 0
                    width: parent.width; wrapMode: Text.Wrap
                    text: Theme.icon("mic") + "  " + Language.t("sound.microphone_in_use_2", { recorder_names: root.recorderNames })
                    color: Theme.error
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                VolumeRow {
                    width: parent.width
                    visible: root.source !== null
                    node: root.source
                    icon: root.source?.audio?.muted ? Theme.icon("micOff") : Theme.icon("mic")
                    title: root.label(root.source)
                    monitor: micLevel
                }
                CardList {   // the devices
                    width: parent.width
                    spacing: 0
                    visible: root.sources.length > 1
                    Repeater {
                        model: root.sources
                        delegate: DeviceRow {
                            required property var modelData
                            width: parent.width
                            node: modelData
                            icon: Theme.icon("mic")
                            current: modelData === root.source
                            onPicked: Pipewire.preferredDefaultAudioSource = modelData
                        }
                    }
                }

                Item { width: Theme.px(1); height: Theme.px(4) }
                Rectangle { width: parent.width; height: Theme.px(1); color: Theme.bgHigh }

                // apps
                Heading { text: Language.t("sound.apps") }
                Text {
                    visible: root.apps.length === 0
                    text: Language.t("sound.no_apps_are_playing_sound")
                    color: Theme.textFaint
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                Repeater {
                    model: root.apps
                    delegate: VolumeRow {
                        required property var modelData
                        width: parent.width
                        node: modelData
                        icon: root.volIcon(modelData.audio?.volume ?? 0, modelData.audio?.muted ?? false)
                        title: root.appName(modelData)
                        subtitle: modelData.properties?.["media.name"] ?? ""
                    }
                }
            }
        }
    } }
}
