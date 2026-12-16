import QtQuick
import qs.elements
import "../../elements/ThemeMaker.js" as ThemeMaker
import "../../elements/ColourNames.js" as ColourNames

// A colour picker, for the theme editor's colour box (ThemeEditor.qml), as most drawing programs have it:
// a square of one hue (across: grey to full colour; down: light to dark) and beside it a strip with the hues.
// A click or a drag in either picks (`picked(hue, strength, light)`: HSV, hue 0–360, the others 0–1).
// Only gradients laid on each other, which are exactly HSV: nothing worked out per pixel, no Canvas.
// The keyboard: two stops of the bar's navigation. The square: ←/→ how strong, ↑/↓ how light; the strip:
// any arrow, the hue. At an edge ↑/↓ go on to the next thing. Like Slider they never take Qt's focus
// themselves (a key handler): Tab out of a field then moved the focus behind the navigation's back.
// Its own file: an inline component new in an update isn't found.
Row {
    id: pick
    property real hue: 0
    property real strength: 0.5
    property real light: 0.5
    property string accessibleName: ""      // whose colour ("Error: Colour picker")
    property string accessibleHue: ""       // the strip's ("Error: Hue")
    property string accessibleValue: ""     // the colour in words and as #rrggbb
    // (the hue alone: "green", though the full colour itself is a light green)
    readonly property string hueName: Language.t("bar.colour." + ColourNames.keyOf(ThemeMaker.rgbToOklch(ThemeMaker.hsvToRgb(hue, 1, 1))).replace(/^(light|dark|greyish)_/, ""))
    signal picked(real hue, real strength, real light)

    spacing: Theme.space(2)
    readonly property real side: Theme.px(170)
    readonly property real ringSize: Theme.px(14)
    function clamp(v) { return Math.max(0, Math.min(1, v)) }

    Item {
        id: square
        width: pick.side; height: width
        Accessible.role: Accessible.ColorChooser
        Accessible.name: Accessibility.label(pick.accessibleName, pick.accessibleValue)
        readonly property bool a11ySpeaks: true
        function navAdjust(d) { pick.picked(pick.hue, pick.clamp(pick.strength + d * 0.02), pick.light) }
        function navOwnKey(k) {
            const d = k === Qt.Key_Up ? 0.02 : k === Qt.Key_Down ? -0.02 : 0;
            const to = pick.clamp(pick.light + d);
            if (!d || to === pick.light) return false;
            pick.picked(pick.hue, pick.strength, to);
            return true;
        }
        Rectangle {     // white → the hue's full colour
            anchors.fill: parent
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop { position: 0; color: "#ffffff" }
                GradientStop { position: 1; color: Qt.hsva((pick.hue % 360) / 360, 1, 1, 1) }
            }
        }
        Rectangle {     // and darker downwards, to black
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0; color: "#00000000" }
                GradientStop { position: 1; color: "#ff000000" }
            }
        }
        // where the colour is: a white ring with a black edge, seen on every colour of the square (fixed
        // on purpose: the theme's own colours are the ones being changed under it)
        Rectangle {
            width: pick.ringSize; height: width; radius: width / 2
            x: pick.strength * square.width - width / 2
            y: (1 - pick.light) * square.height - height / 2
            color: "transparent"
            border.width: Theme.px(3); border.color: "#000000"
            Rectangle {
                anchors.fill: parent; anchors.margins: Theme.px(1)
                radius: width / 2
                color: "transparent"
                border.width: Theme.px(1.5); border.color: "#ffffff"
            }
        }
        MouseArea {
            anchors.fill: parent
            preventStealing: true
            cursorShape: Qt.CrossCursor
            function at(m) { pick.picked(pick.hue, pick.clamp(m.x / width), pick.clamp(1 - m.y / height)) }
            onPressed: m => at(m)
            onPositionChanged: m => { if (pressed) at(m) }
        }
    }
    Item {
        id: strip
        width: Theme.px(20); height: pick.side
        Accessible.role: Accessible.Slider
        Accessible.name: Accessibility.label(pick.accessibleHue, pick.hueName + ", " + Math.round(pick.hue) + "°")
        readonly property bool a11ySpeaks: true
        function navAdjust(d) { pick.picked((pick.hue + d * 5 + 360) % 360, pick.strength, pick.light) }
        function navOwnKey(k) {     // (↓ is down the strip)
            const d = k === Qt.Key_Up ? -5 : k === Qt.Key_Down ? 5 : 0;
            const to = Math.max(0, Math.min(355, pick.hue + d));
            if (!d || (to - pick.hue) * d <= 0) return false;
            pick.picked(to, pick.strength, pick.light);
            return true;
        }
        Rectangle {
            anchors.fill: parent
            gradient: Gradient {    // (the six full colours and back: between two of them HSV is a straight line)
                GradientStop { position: 0; color: "#ff0000" }
                GradientStop { position: 1 / 6; color: "#ffff00" }
                GradientStop { position: 2 / 6; color: "#00ff00" }
                GradientStop { position: 3 / 6; color: "#00ffff" }
                GradientStop { position: 4 / 6; color: "#0000ff" }
                GradientStop { position: 5 / 6; color: "#ff00ff" }
                GradientStop { position: 1; color: "#ff0000" }
            }
        }
        Rectangle {     // where the hue is: as the square's ring, a bar across
            anchors.horizontalCenter: parent.horizontalCenter
            width: parent.width + Theme.px(6); height: Theme.px(8)
            y: pick.hue / 360 * strip.height - height / 2
            color: "transparent"
            border.width: Theme.px(3); border.color: "#000000"
            Rectangle {
                anchors.fill: parent; anchors.margins: Theme.px(1)
                color: "transparent"
                border.width: Theme.px(1.5); border.color: "#ffffff"
            }
        }
        MouseArea {
            anchors.fill: parent
            anchors.leftMargin: -Theme.space(1); anchors.rightMargin: -Theme.space(1)
            preventStealing: true
            cursorShape: Qt.PointingHandCursor
            function at(m) { pick.picked(Math.min(359, pick.clamp(m.y / height) * 360), pick.strength, pick.light) }
            onPressed: m => at(m)
            onPositionChanged: m => { if (pressed) at(m) }
        }
    }
}
