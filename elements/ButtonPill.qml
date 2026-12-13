import QtQuick
import Quickshell
import Quickshell.Widgets
import "SideGlyph.js" as SideGlyph

// A button pill of a PillBox: something that does its own thing on click and opens nothing
// (a workspace, a special workspace, a tray icon, a lock key, …). An icon (a glyph or an image),
// a label and/or a count. While another pill's card is open, it's a tab along the card's top.
// A set of them can come from a Repeater (WorkspacesPill, TrayPill).
//
//   ButtonPill {
//       icon: "\u{f27b}"; text: "signal"; count: unread
//       active: shownOnThisMonitor          (highlighted: its workspace is showing)
//       onClicked: m => …                   onScrolled: dir => …
//   }
Rectangle {
    id: pill
    property var box: null                 // set by the PillBox
    property bool open: box ? box.cardShown : false   // a card is open over the box → a tab
    property bool active: false             // what it stands for is showing (its workspace)
    property bool urgent: false             // something happened there
    property string icon: ""
    property url image: ""                  // an image icon instead of a glyph (tray)
    property int imageSize: Theme.px(14)
    // a themed icon ("image://icon/<name>") that no installed icon theme has
    readonly property bool imageMissing: {
        const s = image.toString();
        return s.startsWith("image://icon/") && Quickshell.iconPath(s.slice(13).split("?")[0], true) === "";
    }
    property string text: ""                // a label after the icon
    property color iconColor: Theme.text
    property color textColor: iconColor
    property color hoverColor: Theme.buttonText // icon and label while hovered
    property int count: 0                   // shown after the label when > 0
    property int padding: Theme.space(2)                 // either side of the content
    property int fixedWidth: 0              // > 0: this wide with the content centred
    property int acceptedButtons: Qt.LeftButton
    property bool clickable: true           // false: just shows something (no hand cursor)
    property bool away: false               // hidden for now (e.g. to make room), whatever else it shows
    property var dateTime: null             // its own times and dates over config.json's (DateTime.qml)
    property var units: null                // its own units over config.json's (Units.qml)
    // whether it wants to be in the box (set this, not `visible`: a hidden box hides its pills too,
    // so `visible` can't tell the box whether to come back)
    property bool shown: !away
    // set by the bar when its rows don't fit the screen (config.json "giveWay"): its short form
    property bool compact: false
    // on a side bar: its text too, in rows, or its glyphs alone (the default); see CardPill.sideText
    property bool sideText: false
    // optional (a setting; cava's default): the first to give way on a narrow screen. The bar then sets
    // `yielded`: it shrinks away whatever `shown` says, and comes back once its row has room for all of it
    property bool optional: false
    property bool yielded: false
    readonly property bool seen: visible         // on a bar (its backend keeps polling for it: Seen.qml)
    property bool wheelEnabled: false
    readonly property alias hovered: ma.containsMouse
    // for screen readers: what it is ("Workspace 2"); they hear it with what it shows (Accessibility.qml)
    property string accessibleName: ""
    Accessible.role: Accessible.Button
    Accessible.ignored: !visible      // hidden (or in a hidden card): out of the screen reader's tree
    readonly property bool a11ySpeaks: true   // Accessibility.spoken finds it from its inner mouse area
    Accessible.name: Accessibility.label(accessibleName || objectName, [text, count > 0 ? count : ""].join(" "))
    Accessible.onPressAction: if (clickable) clicked({ button: Qt.LeftButton, accepted: false, x: 0, y: 0 })
    signal clicked(var mouse)
    signal scrolled(int dir)                // with wheelEnabled: +1 up, -1 down

    // coming and going: it grows in and shrinks away (width and opacity) instead of popping, and stays
    // in the box until it's gone (`present`, which the box asks); so does a yielded one
    property real reveal: shown && !yielded ? 1 : 0
    Behavior on reveal { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
    readonly property bool present: (shown && !yielded) || reveal > 0
    // its width when shown (while it's hidden too: what bringing it back would take)
    // (on a side bar: along it, its upright content's height)
    readonly property bool turned: box?.turned ?? false
    // (a pill drawing along the bar without text, cava's bars: its own length there too)
    // (a side bar left it nothing, its text off or too long and no glyph: its name's first letter instead)
    readonly property bool bare: upright && row.implicitHeight === 0 && SideGlyph.lostIn(row)
    // (an image alone, the tray's: the image's room whether it loads or the app glyph stands in, so a row
    // of them is evenly spaced, along a side bar too)
    readonly property bool imageOnly: image.toString() !== "" && icon === "" && text === "" && count === 0
    readonly property real laidWidth: turned ? (bare ? Math.ceil(letter.implicitHeight) + 2 * padding
                                               : fixedWidth > 0 && row.implicitHeight === 0 ? fixedWidth
                                               : imageOnly ? imageSize + 2 * padding : Math.ceil(row.implicitHeight) + 2 * padding)
                                     : fixedWidth > 0 ? fixedWidth : imageOnly ? imageSize + 2 * padding : Math.ceil(row.implicitWidth) + 2 * padding
    // ── a side bar: hovered (or the keyboard on it), one with text folds out sideways over the screen,
    // laid out as on a top bar (CardPill.folded); its place on the bar stays as it is ──
    readonly property bool navOn: (box?.window?.navActive ?? false) && box.window.navPill === pill && box.window.navLevel === "bar"
    readonly property bool foldWanted: turned && present && (text !== "" || count > 0) && (ma.containsMouse || navOn)
    onFoldWantedChanged: if (foldWanted && box) box.foldStart(pill)
    readonly property bool folded: turned && box !== null && box.foldPill === pill
    function foldClicked(m) { pill.clicked(m) }     // a click on its fold (PillBox): the pill's
    readonly property bool upright: turned && !folded
    readonly property real foldLength: !folded ? height
        : Math.min((box?.window?.screen?.width ?? 1280) / 2, Math.max(height, Math.ceil(row.implicitWidth) + 2 * padding))
    property real keptWidth: 0
    onLaidWidthChanged: if (!folded) keptWidth = laidWidth
    Component.onCompleted: keptWidth = laidWidth
    readonly property real naturalWidth: folded ? keptWidth : laidWidth

    z: 20
    visible: present
    opacity: reveal
    clip: reveal < 1
    width: Math.round(naturalWidth * reveal)
    height: box?.pillThick ?? Theme.pillHeight
    topLeftRadius: box ? box.tabRadius(pill, "tl") : 0
    bottomLeftRadius: box ? box.tabRadius(pill, "bl") : 0
    bottomRightRadius: box ? box.tabRadius(pill, "br") : 0
    topRightRadius: box ? box.tabRadius(pill, "tr") : 0
    color: urgent ? Theme.urgent
         : active ? Theme.focused
         : !open ? "transparent"   // the box's own colour shows through
         : hovered ? Theme.bgHigh : Theme.bgRaised
    Behavior on color { ColorAnimation { duration: Theme.ms(150) } }

    Rectangle {   // (folded out) its own background, across the screen beside the bar
        visible: pill.folded
        width: pill.width; height: pill.foldLength
        radius: Theme.radius
        color: Theme.see(pill.box ? pill.box.color : Theme.bgSolid)
        border.width: Math.max(1, Theme.px(1)); border.color: Theme.bgHigh
    }
    // its content; on a side bar turned back upright (the bar's stage is on its side), across the bar,
    // stacked in rows of sideChars characters (TabRow, Glyph)
    Item {
        id: content
        readonly property int sideChars: pill.upright ? (pill.box?.window?.sideChars ?? 2) : 0
        readonly property bool sideText: pill.sideText
        width: pill.turned ? pill.foldLength : pill.width
        height: pill.turned ? pill.width : pill.height
        transform: Matrix4x4 { matrix: pill.box ? pill.box.uprightMatrix(content.width) : Qt.matrix4x4() }
    TabRow {
        id: row
        x: pill.turned ? Math.round((content.width - width) / 2) : pill.fixedWidth > 0 || pill.imageOnly ? Math.round((pill.width - implicitWidth) / 2) : pill.padding
        y: pill.upright && !pill.imageOnly ? pill.padding : Math.round((content.height - height) / 2)
        spacing: Theme.space(1)
        Glyph {
            visible: pill.icon !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: pill.icon
            keep: true
            color: pill.hovered ? pill.hoverColor : pill.iconColor
            Badge { count: pill.count }
        }
        IconImage {
            visible: pill.image.toString() !== "" && !pill.imageMissing
            anchors.verticalCenter: parent.verticalCenter
            implicitSize: pill.imageSize
            source: pill.image
        }
        Glyph {     // a themed icon the icon theme doesn't have (Qt would draw a magenta square): the app glyph
            visible: pill.imageMissing
            anchors.verticalCenter: parent.verticalCenter
            text: Theme.icon("app")
            color: pill.hovered ? pill.hoverColor : pill.iconColor
        }
        Glyph {
            visible: pill.text !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: pill.text
            color: pill.hovered ? pill.hoverColor : pill.textColor
        }
        Glyph {
            visible: pill.count > 0
            anchors.verticalCenter: parent.verticalCenter
            text: pill.count
            color: Theme.text
        }
    }
    Glyph {     // (bare) the first letter
        id: letter
        visible: pill.bare && !pill.folded
        icon: true
        x: Math.round((content.width - width) / 2); y: pill.padding
        text: pill.bare ? SideGlyph.letterOf(Language.pillName(pill.objectName) || pill.accessibleName) : ""
        color: pill.hovered ? pill.hoverColor : pill.textColor
    }
    }
    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: pill.acceptedButtons
        cursorShape: pill.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: m => pill.clicked(m)
    }
    WheelArea {
        anchors.fill: parent
        z: 1
        enabled: pill.wheelEnabled
        visible: pill.wheelEnabled
        onStep: dir => pill.scrolled(dir)
    }
}
