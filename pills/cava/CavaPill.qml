import QtQuick
import qs.elements
import qs.pills.cava

// CavaPill: audio bars in the theme's colours while something plays (hidden otherwise). Each bar
// shows a slice of one gradient over the pill's height — the accent at the bottom, the highlight,
// the warning colour at the top — so loud bars reach the warm colours, like the cava theme
// (theming/cava). The audio is Cava.qml (one cava for every monitor).
ButtonPill {
    id: root
    accessibleName: Language.t("cava.audio_bars")      // for screen readers

    // ── settings: defaults in CavaConfig.json, your own in config.json ──
    property int bars: 12
    property int framerate: 30
    property string direction: "up"        // the bars in the pill: "up", "down" or "center" (from the middle)
    onBarsChanged: Cava.bars = Math.max(2, Math.min(64, bars))
    onFramerateChanged: Cava.framerate = Math.max(10, Math.min(60, framerate))

    readonly property int barWidth: Theme.px(3)
    readonly property int gap: Theme.px(2)
    shown: !away && Cava.playing && !Theme.reduceMotion     // moving bars: not with reduceMotion (cava stops too)
    clickable: false
    fixedWidth: Cava.bars * (barWidth + gap) - gap + 2 * Theme.px(10)
    hoverColor: Theme.text

    // cava runs while a pill shows it
    property bool counted: false
    function count(on) {
        if (on && !counted) { Cava.users += 1; counted = true }
        else if (!on && counted) { Cava.users -= 1; counted = false }
    }
    onVisibleChanged: count(visible)
    Component.onCompleted: { Cava.bars = Math.max(2, Math.min(64, bars)); Cava.framerate = Math.max(10, Math.min(60, framerate)); count(visible) }
    Component.onDestruction: count(false)

    // ── beside a card that grew out of a neighbouring pill: the room the box offers (PillBox.sideRoomOf) ──
    // Whose card it is doesn't matter. The room's shape decides: a squat one (a peek) gets the bars
    // taller, glued to the card's far edge; a tall one (an expanded player) a strip of bars down the
    // card's side, reaching out from it. The choice is kept while the card shrinks back.
    readonly property var room: box?.sideRoomOf(root) ?? null
    readonly property bool flipped: room?.flipped ?? (box?.flipped ?? false)
    readonly property bool cardOnRight: room?.cardSide === "right"
    property bool asStrip: false
    readonly property bool tall: room !== null && room.open && room.height >= 3 * root.width
    onTallChanged: if (room && room.open) asStrip = tall
    onRoomChanged: if (room && room.open) asStrip = tall
    readonly property bool stripOn: room !== null && asStrip
    // how far the room reaches from the pill's top (its far edge, live: no animation of its own)
    // (the pill's own thickness: a side bar's is the bar's)
    readonly property real reach: room ? Math.max(root.height - Theme.px(4), room.height - Theme.space(2)) : root.height - Theme.px(4)

    // the bars: in the pill, or taller down a squat room; they give way to the strip in a tall one
    Row {
        id: barRow
        anchors.horizontalCenter: parent.horizontalCenter
        // (on the bottom edge the room reaches up: so do the bars)
        y: root.flipped ? root.height - Theme.px(4) - height : Theme.px(4)
        height: root.stripOn ? root.height - Theme.px(8) : root.reach - Theme.px(4)
        opacity: root.stripOn ? 0 : 1
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: Theme.ms(root.stripOn ? 90 : 220) } }
        spacing: root.gap
        Repeater {
            model: Cava.bars
            Item {
                required property int index
                width: root.barWidth; height: parent.height
                readonly property real v: Cava.values[index] ?? 0
                // the bar: a part of one gradient as long as the room, as tall as the sound; the warm end
                // at its tip ("center": out from the middle both ways)
                Item {
                    width: parent.width
                    height: Math.max(1, Math.round(parent.height * parent.v))
                    y: root.direction === "down" ? 0
                       : root.direction === "center" ? Math.round((parent.height - height) / 2)
                       : parent.height - height
                    clip: true
                    Rectangle {
                        y: root.direction === "down" ? 0
                           : root.direction === "center" ? -Math.round((barRow.height - parent.height) / 2)
                           : parent.height - height
                        width: parent.width; height: barRow.height
                        radius: Theme.px(1)
                        gradient: Gradient {
                            GradientStop { position: 0.0; color: root.direction === "down" ? Theme.accent : Theme.warning }
                            GradientStop { position: root.direction === "center" ? 0.25 : 0.5; color: Theme.highlight }
                            GradientStop { position: root.direction === "center" ? 0.5 : 1.0; color: root.direction === "down" ? Theme.warning : Theme.accent }
                            GradientStop { position: root.direction === "center" ? 0.75 : 1.0; color: root.direction === "center" ? Theme.highlight : (root.direction === "down" ? Theme.warning : Theme.accent) }
                            GradientStop { position: 1.0; color: root.direction === "center" ? Theme.warning : (root.direction === "down" ? Theme.warning : Theme.accent) }
                        }
                    }
                }
            }
        }
    }

    // the strip: down the card's side from the pill's far edge, as wide as the pill; each bar starts at
    // the card's side and reaches out, more of them (between cava's values) as the room is longer
    Item {
        id: aside
        visible: opacity > 0
        opacity: root.stripOn && root.room.open && root.visible ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Theme.ms(root.stripOn && root.room.open ? 220 : 90) } }
        x: Theme.px(4); width: root.width - Theme.px(8)
        y: root.flipped ? Theme.pillHeight - Theme.px(4) - height : Theme.px(4)
        height: root.stripOn ? root.reach - Theme.px(4) : 0
        clip: true
        readonly property int step: root.barWidth + root.gap
        readonly property int count: Math.max(2, Math.floor(height / step))
        // the value at a place along the strip, between cava's own bars
        function valueAt(i) {
            const v = Cava.values, n = v.length;
            if (n < 2) return n ? (v[0] ?? 0) : 0;
            const f = i * (n - 1) / Math.max(1, count - 1), k = Math.floor(f), t = f - k;
            return (v[k] ?? 0) * (1 - t) + (v[Math.min(n - 1, k + 1)] ?? 0) * t;
        }
        Column {
            spacing: root.gap
            Repeater {
                model: aside.visible ? aside.count : 0
                Item {
                    required property int index
                    width: aside.width; height: root.barWidth
                    // the bar: from the card's side, as long as the sound (cava's first bar next to the pill)
                    Item {
                        x: root.cardOnRight ? parent.width - width : 0
                        width: Math.max(1, Math.round(parent.width * aside.valueAt(root.flipped ? aside.count - 1 - index : index)))
                        height: parent.height
                        clip: true
                        Rectangle {
                            x: root.cardOnRight ? parent.width - width : 0
                            width: aside.width; height: parent.height
                            radius: Theme.px(1)
                            gradient: Gradient {
                                orientation: Gradient.Horizontal
                                GradientStop { position: 0.0; color: root.cardOnRight ? Theme.warning : Theme.accent }
                                GradientStop { position: 0.5; color: Theme.highlight }
                                GradientStop { position: 1.0; color: root.cardOnRight ? Theme.accent : Theme.warning }
                            }
                        }
                    }
                }
            }
        }
    }
}
