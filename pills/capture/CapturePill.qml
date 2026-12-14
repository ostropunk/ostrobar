import QtQuick
import Quickshell
import qs.elements
import qs.pills.capture

// CapturePill: screenshots and screen recordings. In the bar: a camera; while recording a red dot
// and the time (a click stops it). Hover: a screenshot of an area / a window / the screen, a
// recording of an area or the screen with the sound you pick (none, what you hear, + microphone),
// the last screenshot. Keys (hyprland.lua): Print area · Shift+Print window · Ctrl+Print screen ·
// Super+Shift+R recording on/off. The work is Capture.qml and scripts/capture.sh.
CardPill {
    id: root
    accessibleName: Language.t("capture.screen_capture") + (Capture.shared && !Capture.recording ? ", " + Language.t("capture.the_screen_is_being_recorded_or") : "")      // for screen readers
    // what it's doing, said with its name: the count-in, the recording and its time
    accessibleValue: [Capture.counting ? Capture.startsIn(Capture.remaining)
                      : Capture.recording ? Language.t("capture.recording") + ", " + Capture.elapsed : "",
                      Capture.streaming ? Language.t("capture.live") + ", " + Capture.streamElapsed : "",
                      Capture.replaying ? Language.t("capture.replay_buffer_on") : ""].filter(x => x).join(", ")
    // the count-in and the recording's start, said once: by the pill on the monitor it's on
    Connections {
        target: Capture
        function onSay(text, screen) {
            if (root.window?.screen?.name === screen) root.Accessible.announce(text, Accessible.Assertive);
        }
        function onLastShotChanged() { if (root.open) Capture.checkLastShot() }
        function onToggleRequested() {
            if (!root.here) return;
            if (root.pinned) root.pinned = false;
            else { root.pin(); root.takeFocus() }
        }
    }
    // the last screenshot: shown only while its file is there (moved or deleted since: not shown)
    // (whether a stream address is kept, again: set up in a terminal meanwhile, the card offered setup until a restart)
    onOpenChanged: if (open) { Capture.checkLastShot(); Capture.checkStream() }

    // ── settings: defaults in CaptureConfig.json, your own in config.json (Capture reads them itself) ──
    property string shotFolder: ""
    property string videoFolder: ""
    property int replaySeconds: 30
    property int streamBitrate: 6000

    // a click while recording (or counting in) stops it (else: pin the card, as usual)
    onClicked: m => { if ((Capture.recording || Capture.counting) && m.button === Qt.LeftButton) { Capture.stop(); m.accepted = true } }

    // the card closes before a screenshot, so it isn't in it
    function shoot(mode) { dismiss(); later.mode = mode; later.restart() }
    Timer { id: later; property string mode: ""; interval: 350; onTriggered: Capture.shot(mode) }
    function record(mode) { dismiss(); recLater.mode = mode; recLater.restart() }
    Timer { id: recLater; property string mode: ""; interval: 350; onTriggered: Capture.record(mode, "") }

    tabInset: Theme.px(10)
    tab: TabRow {
        spacing: Theme.space(1.5)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            // recording here: a red dot that breathes; another app recording or sharing the screen: a still one
            text: Capture.recording || Capture.shared ? Theme.icon("record") : Theme.icon("camera")
            color: Capture.recording ? Theme.error : Capture.shared ? Theme.warning : Theme.text
            icon: true
            SequentialAnimation on opacity {   // the recording dot breathes
                running: Capture.recording && !Theme.reduceMotion; loops: Animation.Infinite
                NumberAnimation { to: 0.35; duration: Theme.ms(700) }
                NumberAnimation { to: 1; duration: Theme.ms(700) }
                onStopped: parent.opacity = 1
            }
        }
        Glyph {
            visible: Capture.recording || Capture.counting
            anchors.verticalCenter: parent.verticalCenter
            text: Capture.counting ? String(Capture.remaining) : Capture.elapsed
            color: Theme.error
        }
        Glyph {     // live: a word, not colour alone, and how long
            visible: Capture.streaming
            anchors.verticalCenter: parent.verticalCenter
            text: Language.t("capture.live_2") + " " + Capture.streamElapsed
            color: Theme.error
        }
        Glyph {     // the replay buffer keeps the last seconds
            visible: Capture.replaying
            anchors.verticalCenter: parent.verticalCenter
            text: Theme.icon("replay")
            color: Theme.accent
            icon: true
        }
    }

    // a square button with an icon and a word
    component Tile: Rectangle {
        id: tile
        property string icon
        property string label
        property bool danger: false
        property string section              // for screen readers: "Screenshot" / "Recording" before the label
        property string keys                 // its keyboard shortcut, said after its name (the hint lines show them)
        signal clicked
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Button
        Accessible.name: Accessibility.clean((tile.section ? tile.section + ": " : "") + tile.label)
        Accessible.description: tile.keys
        Accessible.ignored: !visible
        Accessible.onPressAction: tile.clicked()
        width: Theme.px(104); height: Theme.px(56); radius: Theme.px(10)
        color: ma.containsMouse ? (danger ? Theme.error : Theme.bgHigh) : Theme.bgRaised
        border.width: Theme.px(1); border.color: danger ? Theme.error : Theme.border
        Column {
            anchors.centerIn: parent
            spacing: Theme.space(0.5)
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: tile.icon
                color: ma.containsMouse && tile.danger ? Theme.textOnAccent : tile.danger ? Theme.error : Theme.text
                font.family: Theme.font; font.pixelSize: Theme.px(18)
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                text: tile.label
                color: ma.containsMouse && tile.danger ? Theme.textOnAccent : Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
        }
        MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: tile.clicked() }
    }
    component Hint: Text {
        color: Theme.textFaint
        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
    }

    peekWidth: Theme.card("S")
    peekHeight: peek ? peek.bodyBottom + Theme.px(12) : Theme.px(300)
    peekView: Component { Item {
        readonly property real bodyBottom: scroller.y + scroller.height     // (the pill's size from it)
        width: root.peekWidth; height: root.peekHeight
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Language.t("capture.capture")
        }
        // taller than a small screen: the body scrolls (the wheel; the keyboard keeps its button in view)
        Flickable {
            id: scroller
            x: Theme.px(16); y: Theme.px(36)
            width: parent.width - Theme.px(32)
            height: Math.min(body.height, root.roomHeight - y - Theme.px(12))
            contentWidth: width; contentHeight: body.height
            interactive: contentHeight > height
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds
            CardList {   // the sections, ↑/↓; the tiles and chips of a row ←/→ (elements/CardNavigation.js)
                id: body
                width: scroller.width
                spacing: Theme.space(2)

                Text {      // another app has the screen
                    visible: Capture.shared && !Capture.recording
                    width: parent.width; wrapMode: Text.Wrap
                    text: Theme.icon("record") + "  " + Language.t("capture.the_screen_is_being_recorded_or_2")
                    color: Theme.warning
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                Heading { text: Language.t("capture.screenshot"); height: Theme.px(16) }
                CardRow {
                    spacing: Theme.space(2)
                    Tile { section: Language.t("capture.screenshot"); icon: Theme.icon("area"); label: Language.t("capture.area"); keys: "Print"; onClicked: root.shoot("area") }
                    Tile { section: Language.t("capture.screenshot"); icon: Theme.icon("window"); label: Language.t("capture.window"); keys: "Shift+Print"; onClicked: root.shoot("window") }
                    Tile { section: Language.t("capture.screenshot"); icon: Theme.icon("monitor"); label: Language.t("capture.screen"); keys: "Ctrl+Print"; onClicked: root.shoot("screen") }
                }
                Hint { text: "Print · Shift+Print · Ctrl+Print" }

                Item { width: Theme.px(1); height: Theme.px(2) }
                Heading { text: Language.t("capture.recording"); height: Theme.px(16) }
                CardRow {
                    visible: !Capture.recording
                    spacing: Theme.space(2)
                    Tile { section: Language.t("capture.recording"); icon: Theme.icon("area"); label: Language.t("capture.area"); keys: Capture.recMode === "area" ? "Super+Shift+R" : ""; onClicked: root.record("area") }
                    Tile { section: Language.t("capture.recording"); icon: Theme.icon("monitor"); label: Language.t("capture.screen"); keys: Capture.recMode === "screen" ? "Super+Shift+R" : ""; onClicked: root.record("screen") }
                }
                Tile {
                    visible: Capture.recording
                    width: body.width
                    danger: true
                    icon: Theme.icon("stop")
                    keys: "Super+Shift+R"
                    label: Language.t("capture.stop") + "  ·  " + Capture.elapsed
                    onClicked: Capture.stop()
                }
                CardRow {   // the sound for the next recording (kept)
                    visible: !Capture.recording
                    Repeater {
                        model: [["none", Language.t("capture.no_sound")], ["desktop", Language.t("capture.desktop_sound")], ["both", Language.t("capture.microphone")]]
                        Chip {
                            required property var modelData
                            height: Theme.px(22)
                            text: modelData[1]
                            selected: Capture.audio === modelData[0]
                            accent: Theme.accent
                            onClicked: Capture.audio = modelData[0]
                        }
                    }
                }
                CountInChips { visible: !Capture.recording }     // a count-in before it starts (config "captures")
                Hint { text: "Super+Shift+R · " + Language.t("capture.a_click_on_the_pill_stops") }

                Item { width: Theme.px(1); height: Theme.px(2) }
                Heading { text: Language.t("capture.replay"); height: Theme.px(16) }
                CardRow {   // the last seconds kept in memory all the time, saved when something happened
                    spacing: Theme.space(2)
                    Tile {
                        section: Language.t("capture.replay")
                        icon: Theme.icon("replay")
                        label: Capture.replaying ? Language.t("capture.turn_off") : Language.t("capture.turn_on")
                        keys: "Super+Alt+R"
                        onClicked: Capture.replayToggle()
                    }
                    Tile {
                        visible: Capture.replaying
                        section: Language.t("capture.replay")
                        icon: Theme.icon("download")
                        label: Language.t("capture.save_s", { replay_seconds: Capture.replaySeconds })
                        keys: "Super+Alt+S"
                        onClicked: { root.dismiss(); Capture.replaySave() }
                    }
                }
                Hint { width: body.width; wrapMode: Text.Wrap; text: "Super+Alt+R · Super+Alt+S · " + Language.t("capture.the_last_seconds_of_the_screen", { replay_seconds: Capture.replaySeconds }) }

                Item { width: Theme.px(1); height: Theme.px(2) }
                Heading { text: Language.t("capture.live"); height: Theme.px(16) }
                Tile {
                    visible: Capture.streamReady || Capture.streaming
                    width: body.width
                    danger: Capture.streaming
                    section: Language.t("capture.live")
                    icon: Capture.streaming ? Theme.icon("stop") : Theme.icon("record")
                    label: Capture.streaming ? Language.t("capture.end_the_stream") + "  ·  " + Capture.streamElapsed : Language.t("capture.go_live")
                    keys: "Super+Alt+L"
                    onClicked: Capture.streamToggle()
                }
                Hint {
                    visible: !Capture.streamReady && !Capture.streaming
                    width: body.width; wrapMode: Text.Wrap
                    text: Language.t("capture.not_set_up_where_to_stream", { py: "python3 " + Quickshell.shellPath("pills/capture/scripts/setup.py") })
                }
                Hint { visible: Capture.streamReady || Capture.streaming; width: body.width; wrapMode: Text.Wrap; text: "Super+Alt+L · " + Language.t("capture.the_screen_and_the_sound_chosen") }

                Item { width: Theme.px(1); height: Theme.px(2) }
                Heading { text: Language.t("capture.captures"); height: Theme.px(16) }
                CaptureChoices { width: body.width; chipHeight: Theme.px(22) }

                // the last screenshot: a click opens it
                Item { width: Theme.px(1); height: Theme.px(2); visible: Capture.lastShotThere && shotImage.status === Image.Ready }
                Rectangle {
                    visible: Capture.lastShotThere && shotImage.status === Image.Ready
                    width: body.width; height: Theme.px(120); radius: Theme.px(8)
                    color: Theme.bgRaised
                    clip: true
                    Image {
                        id: shotImage
                        anchors.fill: parent; anchors.margins: Theme.space(1)
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true; cache: false
                        sourceSize.height: Theme.px(240)
                        source: root.open && Capture.lastShotThere ? "file://" + Capture.lastShot : ""
                    }
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Button
                    Accessible.name: Language.t("capture.open_the_last_screenshot")
                    Accessible.ignored: !visible
                    MouseArea {
                        anchors.fill: parent; cursorShape: Qt.PointingHandCursor
                        onClicked: { root.dismiss(); Qt.openUrlExternally("file://" + Capture.lastShot) }
                    }
                }
                // …and sent on (a picture organiser's album); a shot moved away is gone from the card
                SendTo {
                    width: body.width
                    from: "capture"
                    parcel: Capture.lastShotThere ? Share.picture(Capture.lastShot) : null
                    onSent: (receipt, to) => { if (receipt?.ok) root.dismiss() }
                }
            }
        }
    } }
}
