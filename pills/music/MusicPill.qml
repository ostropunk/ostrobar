import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Widgets
import qs.elements
import qs.pills.music

// Music as a pill for any PillBox (Music.qml is the backend). Its card grows out of the pill
// (CardPill.morph), the cover growing with it:
//   pill  : yellow, tiny cover + "▶ Artist - Title" + thin progress line; ▶ plays/pauses, middle-click too
//   hover : the card drops out of the bar — cover, title, artist · album, seek bar, controls
//   click : the full view — big cover, all track info, modes, queue + saved playlists
// The card covers the boxes beside it; nothing in the bar moves. Pairs with MusicClientPill
// (the music client's workspace button) in front of it.
CardPill {
    id: root
    accessibleName: Language.t("music.music")      // for screen readers

    // hover intent: a small delay so sweeping the mouse across the bar doesn't pop it open,
    // and hovering ▶ in the pill doesn't open it at all
    openDelay: 160
    closeDelay: 280
    canOpen: !playBtn.containsMouse
    morph: true
    tabColor: look.color("pill")

    // its own look, the yellow pill: themes/default.json in this folder
    PillTheme { id: look; name: "music" }
    readonly property bool expanded: mode === 2

    // the card grows away from the bar's edge (PillBox.grow): the cover keeps its distance from the
    // edges that stay put (the pill's side, the bar's edge), so it grows with the card in any corner
    readonly property bool fromRight: morphing && box.grow === "left"
    readonly property bool fromBottom: morphing && flipped
    tabInset: morphShown ? Theme.px(28) : Theme.tabInset
    // (28: the cover and the room on its left; the same room after what's written: 6)
    tabWidth: Math.min(Theme.px(380), Theme.px(28) + Math.ceil(collapsedText.implicitWidth) + Theme.px(6))
    peekWidth: Theme.card("S")
    // opened as a plain card (not at its box's end, so no morph: PillBox says why), the box's tabs take
    // the card's top row: everything sits below it (topFor)
    peekHeight: Theme.px(98) + topFor(1)
    // the queue and playlists beside the track: only with MPD (a browser, another player has neither),
    // and while shown (the ≡ button by the controls hides them; remembered across restarts)
    readonly property bool sideShown: Music.isMpd && Music.showQueue
    fullWidth: sideShown ? Theme.card("L") : Theme.px(284)
    fullHeight: Theme.px(444) + topFor(2)

    // middle-click: play/pause (on the pill and on the card); keys while expanded
    acceptedButtons: Qt.LeftButton | Qt.MiddleButton
    onClicked: m => { if (m.button === Qt.MiddleButton) { Music.togglePlay(); m.accepted = true } }
    onCardClicked: m => { if (m.button === Qt.MiddleButton) { Music.togglePlay(); m.accepted = true } }
    onKeyPressed: e => {
        if (e.key === Qt.Key_Space) Music.togglePlay();
        else if (e.key === Qt.Key_Right) Music.next();
        else if (e.key === Qt.Key_Left) Music.previous();
        else return;
        e.accepted = true;
    }
    // the pill's text: ▶ (its button is in the view, over the tab), artist - title, a progress line;
    // the framework fades it while the card is open. While another pill of the box is open, a plain tab
    // on its own colour (closed, or morphing), else on a plain tab of an open card
    readonly property bool onPill: morphShown || !(box?.cardShown ?? false)
    readonly property color pillText: onPill ? look.color("text") : Theme.text
    // between ▶/⏸ and the title: beside it on a top bar, under it on a side bar
    readonly property int gap: Theme.px(6)
    tab: Item {
        // (on a side bar, upright: ▶/⏸ on top, the title scrolling under it across the bar, the progress
        // below; folded out over the screen: as on a top bar)
        height: root.upright ? implicitHeight : parent.height
        implicitHeight: root.upright ? collapsedText.height + root.gap : 0
        width: root.upright ? parent.width : implicitWidth
        implicitWidth: collapsedText.width
        Item {
            id: collapsedText
            y: root.upright ? 0 : Math.round((Theme.pillHeight - height) / 2)
            height: root.upright ? playIcon.height + (root.compact || root.glyphOnly ? 0 : root.gap + pillMarquee.implicitHeight) : pillMarquee.implicitHeight
            implicitWidth: root.upright ? parent.width : playIcon.width + (root.compact ? 0 : root.gap + pillMarquee.width)
            width: implicitWidth
            // ▶ and ⏸ have the same advance width, but the pause bars are drawn off-centre
            // inside it. Centre each glyph on its actual ink (tight bounds) in one fixed box.
            TextMetrics { id: playMetrics; font: glyph.font; text: Theme.icon("play") }
            TextMetrics { id: pauseMetrics; font: glyph.font; text: Theme.icon("pause") }
            Item {
                id: playIcon
                x: root.upright ? Math.round((collapsedText.width - width) / 2) : 0
                readonly property var ink: Music.playing ? playMetrics.tightBoundingRect : pauseMetrics.tightBoundingRect
                width: Math.ceil(Math.max(playMetrics.tightBoundingRect.width, pauseMetrics.tightBoundingRect.width)) + 2
                height: glyph.implicitHeight
                PauseBars {   // ⏸ drawn as bars, centred exactly in the box
                    visible: !Music.playing
                    anchors.centerIn: parent
                    size: Theme.fontSize
                    color: root.pillText
                    opacity: glyph.opacity
                }
                Glyph {   // (sized by its ink: centred in the box by its width)
                    id: glyph
                    visible: Music.playing
                    x: Math.round((playIcon.width - width) / 2)
                    text: Theme.icon("play")
                    color: root.pillText
                    opacity: playBtn.containsMouse ? 0.6 : 1
                }
            }
            MarqueeText {
                id: pillMarquee
                x: root.upright ? 0 : playIcon.width + root.gap
                y: root.upright ? playIcon.height + root.gap : 0
                // compact (a narrow bar), a side bar without its text: ▶/⏸ alone
                width: root.compact || root.glyphOnly ? 0 : root.upright ? collapsedText.width : Math.min(implicitWidth, Theme.px(320))
                visible: !root.compact && !root.glyphOnly
                text: (Music.artist ? Music.artist + " - " : "") + Music.title
                color: root.pillText
                fadeColor: root.onPill ? look.color("pill") : Theme.bgRaised
                running: root.mode === 0
            }
        }
        Rectangle {   // thin progress line along the bottom of the pill (inset from the rounded corners)
            visible: root.onPill && !root.folded      // (folded out: the line under the tab would be off)
            x: root.turned ? Theme.px(4) : Theme.px(4) - root.tabInset
            y: root.turned ? parent.height - 2 : Theme.pillHeight - 2
            height: Theme.px(2); radius: Theme.px(1)
            width: Math.round(((root.turned ? parent.width : root.width) - Theme.px(8)) * Music.progress)
            color: root.pillText
            opacity: 0.35
        }
    }

    // tell the model to poll MPD only while someone is looking
    readonly property bool watching: mode > 0
    onWatchingChanged: Music.watchers += watching ? 1 : -1
    Component.onDestruction: if (watching) Music.watchers -= 1
    onModeChanged: if (mode === 2) centerTimer.restart()
    // keybinds (qs ipc call music toggle / peek) → only the bar on the focused monitor reacts
    Connections {
        target: Music
        function onToggleRequested() { if (root.here) { if (root.pinned) root.close(); else root.pin() } }
        function onPeekRequested() { if (root.here) root.hoverOpen = !root.hoverOpen }
    }


    // scroll the queue to the playing track once the panel is visible (and again if the queue loads late)
    Timer { id: centerTimer; interval: 40; onTriggered: queueList.centerCurrent() }

    // ───────────── the pill, the hover card and the full view: one stage that morphs ─────────────
    peek: Item {
        id: stage
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0

        // ───────────── shared cover art (morphs between all three states) ─────────────
        ClippingRectangle {
            id: art
            // where it is in each layout (pill, hover card, full view: left, top, size, layout width, height),
            // as distances from the edges that stay put; those animate, so it never jumps
            readonly property var lay: root.mode === 2 ? [Theme.px(18), Theme.px(18) + root.topFor(2), Theme.px(248), root.bodyRect.width, root.fullHeight]
                                     : root.mode === 1 ? [Theme.px(13), Theme.px(13) + root.topFor(1), Theme.px(72), root.bodyRect.width, root.peekHeight]
                                     : [Theme.px(6), Theme.px(4), Theme.px(16), root.width, Theme.pillHeight]
            property real nearX: root.fromRight ? lay[3] - lay[0] - lay[2] : lay[0]
            property real nearY: root.fromBottom ? lay[4] - lay[1] - lay[2] : lay[1]
            x: root.fromRight ? stage.width - nearX - width : nearX
            y: root.fromBottom ? stage.height - nearY - height : nearY
            width: lay[2]
            height: width
            radius: root.mode === 0 ? Theme.px(3) : Theme.px(8)
            color: Theme.bgHigh
            Behavior on nearX  { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
            Behavior on nearY  { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
            Behavior on width  { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
            Behavior on radius { NumberAnimation { duration: Theme.anim } }

            Image {
                id: cover
                anchors.fill: parent
                source: Music.artUrl
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                cache: false
                mipmap: true      // clean downscale for the 16px cover in the pill
                smooth: true
                sourceSize.width: Theme.px(512); sourceSize.height: Theme.px(512)
            }
            Text {
                anchors.centerIn: parent
                visible: cover.status !== Image.Ready
                text: Theme.icon("musicNote")
                color: Theme.textDim
                font.family: Theme.font
                font.pixelSize: Math.max(Theme.px(9), art.width * 0.4)
            }
        }

        // ▶ in the pill: play/pause without opening the card (over the tab's own mouse area)
        MouseArea {
            id: playBtn
            x: root.tabRect.x + root.tabInset - Theme.px(6)
            y: root.tabRect.y
            width: playIcon.width + Theme.px(12)
            height: Theme.pillHeight
            enabled: root.mode === 0 && root.morphing
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: Music.togglePlay()
        }

        // ───────────── mode 1: hover card ─────────────
        Item {
            id: hoverLayer
            readonly property string cardLayout: "list"     // the keyboard: the buttons, then the seek bar
            // same order as the pill: art, then the controls, then the text
            x: root.bodyRect.x + Theme.px(98); y: root.bodyRect.y + Theme.px(13) + root.topFor(1)
            width: root.peekWidth - Theme.px(98) - Theme.px(14)
            height: Theme.px(72)
            opacity: root.mode === 1 ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: Theme.ms(root.mode === 1 ? 180 : 80); easing.type: Easing.InQuad } }

            MarqueeText {
                id: hTitle
                x: hControls.width + Theme.px(12); y: Theme.px(1)
                width: parent.width - x
                text: Music.title
                pixelSize: Theme.px(15); bold: true
                running: root.mode === 1
            }
            MarqueeText {
                x: hControls.width + Theme.px(12); y: Theme.px(23)
                width: parent.width - x
                text: Music.artist + (Music.album ? "  ·  " + Music.album : "")
                color: Theme.textSoft
                pixelSize: Theme.fs("body")
                running: root.mode === 1
            }
            CardRow {   // right after the art, like the play button in the pill
                id: hControls
                y: Theme.px(4)
                spacing: Theme.space(0.5)
                IconButton { hint: Language.t("music.previous"); icon: Theme.icon("previous"); size: Theme.px(26); iconSize: Theme.px(11); onClicked: Music.previous() }
                IconButton { hint: Music.playing ? Language.t("music.pause") : Language.t("music.play"); icon: Music.playing ? Theme.icon("pause") : Theme.icon("play"); size: Theme.px(26); iconSize: Theme.px(11); primary: true; onClicked: Music.togglePlay() }
                IconButton { hint: Language.t("music.next"); icon: Theme.icon("next"); size: Theme.px(26); iconSize: Theme.px(11); onClicked: Music.next() }
            }
            SeekBar {
                y: Theme.px(50)
                width: parent.width
            }
        }

        // ───────────── mode 2: expanded panel ─────────────
        Item {
            id: fullLayer
            readonly property string cardLayout: "columns"  // the keyboard: the track (left), the queue (right)
            // fixed size: the content doesn't reflow while the card animates, it gets revealed
            x: root.bodyRect.x; y: root.bodyRect.y + root.topFor(2)
            width: root.fullWidth; height: root.fullHeight - root.topFor(2)
            opacity: root.mode === 2 ? 1 : 0
            visible: opacity > 0
            Behavior on opacity { NumberAnimation { duration: Theme.ms(root.mode === 2 ? 220 : 90); easing.type: Easing.InQuad } }

            Item {   // the track: what it is, the seek bar, the buttons (the wrapper changes nothing on screen)
                readonly property string cardLayout: "list"
                width: parent.width; height: parent.height
                // left column: info + transport
                Column {
                    x: Theme.px(18); y: Theme.px(280)
                    width: Theme.px(248)
                    spacing: Theme.space(0.5)
                    MarqueeText {
                        width: parent.width
                        text: Music.title
                        pixelSize: Theme.px(17); bold: true
                        running: root.mode === 2
                    }
                    MarqueeText {
                        width: parent.width
                        text: Music.artist
                        color: Theme.accent
                        pixelSize: Theme.px(14)
                        running: root.mode === 2
                    }
                    MarqueeText {
                        width: parent.width
                        text: Music.album + (Music.year ? "  ·  " + Music.year : "")
                        color: Theme.textSoft
                        pixelSize: Theme.fs("body")
                        running: root.mode === 2
                    }
                    Text {
                        width: parent.width; elide: Text.ElideRight
                        visible: text !== ""
                        text: [Music.trackNo ? Language.t("music.track", { track_no: Music.trackNo }) : "",
                               Music.isMpd ? Music.audioFormat : ""]
                              .filter(s => s).join("  ·  ")
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
                SeekBar {
                    x: Theme.px(18); y: Theme.px(370)
                    width: Theme.px(248)
                }
                CardRow {
                    y: Theme.px(396)
                    // play in the middle under the cover, whatever is on either side of it
                    x: Theme.px(18 + 124) - (fullPlay.x + fullPlay.width / 2)
                    spacing: Theme.space(2)
                    IconButton { hint: Language.t("music.shuffle"); toggleable: true; icon: Theme.icon("shuffle"); toggled: Music.random; visible: Music.isMpd; onClicked: Music.toggleRandom() }
                    IconButton { hint: Language.t("music.previous"); icon: Theme.icon("previous"); onClicked: Music.previous() }
                    IconButton { id: fullPlay; hint: Music.playing ? Language.t("music.pause") : Language.t("music.play"); icon: Music.playing ? Theme.icon("pause") : Theme.icon("play"); primary: true; size: Theme.px(36); iconSize: Theme.px(15); onClicked: Music.togglePlay() }
                    IconButton { hint: Language.t("music.next"); icon: Theme.icon("next"); onClicked: Music.next() }
                    IconButton { hint: Language.t("music.repeat"); toggleable: true; icon: Music.single ? Theme.icon("repeatOne") : Theme.icon("repeat"); iconSize: Music.single ? Theme.px(16) : Theme.px(13)
                                 toggled: Music.repeat || Music.single; visible: Music.isMpd
                                 // cycle: off → repeat → repeat one → off
                                 onClicked: {
                                     if (!Music.repeat) Music.toggleRepeat();
                                     else if (!Music.single) Music.toggleSingle();
                                     else { Music.toggleRepeat(); Music.toggleSingle() }
                                 } }
                    // the queue and playlists beside the track: shown or hidden (the card narrows)
                    IconButton { hint: Language.t("music.queue"); toggleable: true; icon: Theme.icon("queue"); toggled: Music.showQueue; visible: Music.isMpd; onClicked: Music.toggleQueue() }
                }
            }
            // (no Close: Esc closes, and so does a click anywhere that isn't a button)

            // divider
            Rectangle { visible: root.sideShown; x: Theme.px(284); y: Theme.px(18); width: Theme.px(1); height: parent.height - Theme.px(36); color: Theme.bgHigh }

            // right column: queue / playlists
            Item {
                id: side
                visible: root.sideShown
                x: Theme.px(300); y: Theme.px(16)
                width: parent.width - x - Theme.px(16)
                height: parent.height - Theme.px(32)
                property int tab: 0   // 0 queue, 1 playlists
                readonly property string cardLayout: "list"     // the tabs, then the list

                Item {   // the tabs, then what's in the list
                    readonly property string cardLayout: "row"
                    width: parent.width; height: tabs.height
                    CardRow {
                        id: tabs
                        Repeater {
                            model: [[Theme.icon("queue"), "queue"], [Theme.icon("playlists"), "playlists"]]
                            delegate: Rectangle {
                                required property var modelData
                                required property int index
                                width: Math.ceil(tl.implicitWidth) + Theme.px(22); height: Theme.px(28); radius: Theme.px(14)
                            // a screen reader: the tab and whether it's the one shown ("Playlists, off")
                            readonly property bool a11ySpeaks: true
                            Accessible.role: Accessible.PageTab
                            Accessible.name: Language.t("music.tab." + modelData[1])
                            Accessible.checkable: true
                            Accessible.checked: side.tab === index
                            Accessible.ignored: !visible
                                color: side.tab === index ? Theme.border : tma.containsMouse ? Theme.bgRaised : "transparent"
                                Text {
                                    id: tl
                                    anchors.centerIn: parent
                                    text: modelData[0] + "  " + Language.t("music.tab." + modelData[1])
                                    color: side.tab === index ? Theme.text : Theme.textDim
                                    font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                                }
                                MouseArea { id: tma; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: side.tab = index }
                            }
                        }
                    }
                    Text {
                        anchors.left: tabs.right; anchors.leftMargin: Theme.space(3)
                        anchors.verticalCenter: tabs.verticalCenter
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                        elide: Text.ElideRight
                        text: !Music.isMpd ? "" : side.tab === 0
                              ? Language.t("music.tracks", { count: Music.queue.length }) + " · " + DateTime.clock(Math.floor(Music.queueDuration))
                                + (Music.lastPlaylist ? "  ·  " + Language.t("music.from", { last_playlist: Music.lastPlaylist }) : "")
                              : Language.t("music.saved_playlists", { count: Music.playlists.length })
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }


                ListView {
                    id: queueList
                    readonly property string cardLayout: "list"
                    readonly property bool announcePosition: true
                    visible: Music.isMpd && side.tab === 0
                    y: Theme.px(40); width: parent.width; height: parent.height - y
                    clip: true
                    spacing: Theme.space(0.5)
                    boundsBehavior: Flickable.StopAtBounds
                    model: Music.queue
                    function centerCurrent() {
                        if (count > 0) positionViewAtIndex(Math.max(0, Music.currentPos), ListView.Center);
                    }
                    onCountChanged: if (root.mode === 2) centerTimer.restart()
                    delegate: Rectangle {
                        id: row
                        required property var modelData
                        readonly property bool current: modelData.pos === Music.currentPos
                        width: queueList.width - Theme.px(8)
                        height: Theme.px(34)
                        radius: Theme.px(7)
                        color: current ? Theme.bgHigh : rma.containsMouse ? Theme.bgRaised : "transparent"

                        Text {
                            x: Theme.px(8); width: Theme.px(26)
                            anchors.verticalCenter: parent.verticalCenter
                            horizontalAlignment: Text.AlignRight
                            text: row.current ? (Music.playing ? Theme.icon("play") : Theme.icon("pause")) : rma.containsMouse ? Theme.icon("play") : String(row.modelData.pos + 1)
                            color: row.current ? Theme.highlight : Theme.textFaint
                            font.family: Theme.font; font.pixelSize: row.current || rma.containsMouse ? Theme.px(11) : Theme.px(12)
                        }
                        Column {
                            x: Theme.px(46)
                            width: parent.width - x - dur.width - Theme.px(18)
                            anchors.verticalCenter: parent.verticalCenter
                            Text {
                                width: parent.width; elide: Text.ElideRight
                                text: row.modelData.title
                                color: row.current ? Theme.highlight : Theme.text
                                font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: row.current
                            }
                            Text {
                                width: parent.width; elide: Text.ElideRight
                                text: row.modelData.artist + (row.modelData.album ? "  ·  " + row.modelData.album : "")
                                color: Theme.textDim
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            }
                        }
                        Text {
                            id: dur
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            text: DateTime.clock(Math.floor(row.modelData.duration))
                            color: Theme.textDim
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        RowArea {
                            id: rma
                            onClicked: Music.playPos(row.modelData.pos)
                        }
                    }
                    // slim scrollbar
                    Rectangle {
                        visible: queueList.contentHeight > queueList.height
                        anchors.right: parent.right
                        width: Theme.px(3); radius: Theme.px(2)
                        color: Theme.border
                        y: queueList.visibleArea.yPosition * queueList.height
                        height: queueList.visibleArea.heightRatio * queueList.height
                    }
                }

                ListView {
                    id: playlistList
                    readonly property string cardLayout: "list"
                    readonly property bool announcePosition: true
                    visible: Music.isMpd && side.tab === 1
                    y: Theme.px(40); width: parent.width; height: parent.height - y
                    clip: true
                    spacing: Theme.space(0.5)
                    model: Music.playlists
                    delegate: Rectangle {
                        id: prow
                        required property string modelData
                        readonly property bool loaded: modelData === Music.lastPlaylist
                        width: playlistList.width
                        height: Theme.px(38)
                        radius: Theme.px(7)
                        color: pma.containsMouse ? Theme.bgRaised : "transparent"
                        Text {
                            x: Theme.px(14)
                            anchors.verticalCenter: parent.verticalCenter
                            text: Theme.icon("playlist") + "   " + prow.modelData
                            color: prow.loaded ? Theme.highlight : Theme.text
                            font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                        }
                        Text {
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(3)
                            anchors.verticalCenter: parent.verticalCenter
                            text: prow.loaded ? Language.t("music.loaded") : pma.containsMouse ? Language.t("music.replace_queue_play") + "  " + Theme.icon("play") : ""
                            color: prow.loaded ? Theme.highlight : Theme.textDim
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        RowArea {
                            id: pma
                            onClicked: { Music.loadPlaylist(prow.modelData); side.tab = 0 }
                        }
                    }
                }
            }
        }
    }
}
