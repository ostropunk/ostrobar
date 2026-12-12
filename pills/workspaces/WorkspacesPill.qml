import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland
import Quickshell.Widgets
import qs.elements

// hyprland/workspaces as button pills, one per workspace — put it in any PillBox:
//   PillBox { WorkspacesPill {} }
// All outputs, named and special workspaces shown, waybar's icons. Scroll steps through the
// normal workspaces (no wraparound). special:music and special:signal have pills of their own
// (MusicClientPill, SignalPill), so they're left out here.
// Hovering a workspace that isn't on a screen shows what's open there (its windows: the app's icon
// and title; a click goes to one); "preview": false: no card. A right click keeps it open with the
// first `maxThumbnails` windows as a still picture of themselves ("thumbnails"), taken as it opens
// (one frame each, at the tile's size; gone again with the card), the rest as rows.
Repeater {
    id: root
    property var hidden: ["special:music", "special:signal"]
    property bool preview: true
    property bool sideText: true            // (the framework's: on a side bar each keeps its name, CardPill)
    property bool thumbnails: true
    readonly property int maxThumbnails: 6
    // the windows on a workspace, by its name (Hyprland's own order)
    function windowsOn(ws) { return Hyprland.toplevels.values.filter(t => t.workspace?.name === ws.name) }
    function appOf(t) { return t.wayland?.appId ?? t.lastIpcObject?.class ?? "" }
    function iconOf(t) {
        const e = DesktopEntries.heuristicLookup(appOf(t));
        return e?.icon ? Quickshell.iconPath(e.icon, true) : "";
    }
    function focusWindow(t) { Hyprland.dispatch(`hl.dsp.focus({ window = "address:0x${t.address.replace(/^0x/, "")}" })`) }

    // Hyprland 0.56+ (Lua config): dispatch takes a Lua dispatcher expression.
    // Hyprland 0.57 gives named workspaces ("steam", "game", "krita") no numeric id, so
    // Quickshell reports -1 for them as well as for the special ones: tell them apart by name.
    function isSpecial(ws) { return ws.name.startsWith("special:") }
    function focusWorkspace(ws) {
        if (isSpecial(ws)) Hyprland.dispatch(`hl.dsp.workspace.toggle_special(${JSON.stringify(ws.name.replace(/^special:/, ""))})`);
        else if (ws.id > 0) Hyprland.dispatch(`hl.dsp.focus({ workspace = ${JSON.stringify(String(ws.id))} })`);
        else Hyprland.dispatch(`hl.dsp.focus({ workspace = ${JSON.stringify("name:" + ws.name)} })`);
    }
    // numbered first, then named ones, then special ones; one entry per name
    function rank(w) { return isSpecial(w) ? 2e6 : w.id > 0 ? w.id : 1e6 }
    readonly property var sorted: {
        const seen = new Set();
        return [...Hyprland.workspaces.values]
            .filter(w => !hidden.includes(w.name) && !seen.has(w.name) && seen.add(w.name))
            .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
    }
    function step(dir) {
        const list = sorted.filter(w => !isSpecial(w));
        const i = list.findIndex(w => w.name === Hyprland.focusedWorkspace?.name);
        const next = list[Math.max(0, Math.min(list.length - 1, i - dir))];
        if (next && next.name !== Hyprland.focusedWorkspace?.name) focusWorkspace(next);
    }

    // (a ScriptModel keeps each workspace's pill when the list changes: a plain array would make them
    // all again on every change, an open card with them)
    model: ScriptModel { values: root.sorted }
    delegate: CardPill {
        id: ws
        objectName: "workspaces"
        required property var modelData
        sideText: root.sideText
        readonly property string shortName: modelData.name.replace(/^special:/, "")
        // ⚠ something happened there (urgent window), ◉ shown on a monitor,
        // app icon for named workspaces, ◯ otherwise
        readonly property string glyph: modelData.urgent ? Theme.icon("warning")
                                      : modelData.active ? Theme.icon("workspaceShown")
                                      : Theme.icon("workspace." + shortName, Theme.icon("workspace"))   // a named one's own
        readonly property var windows: root.windowsOn(modelData)
        accessibleName: Language.t("workspaces.workspace", { short_name: shortName }) + (modelData.urgent ? ", " + Language.t("workspaces.needs_attention") : modelData.active ? ", " + Language.t("workspaces.shown") : "")
        tabInset: Theme.space(1)
        tabColor: modelData.urgent ? Theme.urgent : modelData.focused ? Theme.focused : "transparent"
        // (one on a screen is in view already; an empty one has nothing to show)
        canOpen: root.preview && !modelData.active && windows.length > 0
        tab: Glyph {
            y: Math.round((parent.height - implicitHeight) / 2)
            text: ws.glyph + " " + ws.shortName
            // while its card is open: in the accent, so it's clear which workspace the card shows
            color: ws.open ? Theme.accent : Theme.buttonText
            Behavior on color { ColorAnimation { duration: Theme.ms(150) } }
            // scroll on the pill: the next / previous workspace (over the whole tab, on any edge)
            TabWheel { onStep: dir => root.step(dir) }
        }
        // a click goes there; a right click keeps the card open, with the thumbnails
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onClicked: m => {
            m.accepted = true;
            if (m.button === Qt.RightButton) { if (ws.canOpen) ws.togglePin() }
            else { ws.close(); root.focusWorkspace(modelData) }
        }

        readonly property int rowHeight: Theme.px(36)
        // thumbnails: tiles in two columns (one for a lone window, three for more than four), a 16:10
        // picture over the title
        // (a window closing goes at once; one coming in, new or moving up as a tiled one closes, waits
        // until the windows have been still 500 ms: each picture is a capture asked of Hyprland, and one
        // asked of a window closing that moment kills the bar's Wayland connection, a Hyprland bug:
        // closing many windows at once did it)
        property var tiled: []
        readonly property var listed: windows.filter(w => !tiled.includes(w))
        readonly property bool thumbnailsOn: root.thumbnails
        function retile() { tiled = thumbnailsOn ? windows.slice(0, root.maxThumbnails) : [] }
        onWindowsChanged: {
            const kept = tiled.filter(w => windows.includes(w));
            if (kept.length !== tiled.length) tiled = kept;
            settle.restart();
        }
        onThumbnailsOnChanged: retile()
        Component.onCompleted: retile()
        Timer { id: settle; interval: 500; onTriggered: ws.retile() }
        readonly property int columns: tiled.length > 4 ? 3 : tiled.length > 1 ? 2 : 1
        readonly property int gap: Theme.px(8)
        readonly property real tileWidth: Math.floor((fullWidth - Theme.px(16) - (columns - 1) * gap) / columns)
        readonly property real shotHeight: Math.round(tileWidth * 10 / 16)
        readonly property real tileHeight: shotHeight + Theme.px(34)
        // hover: the windows as rows; pinned (a right click): the thumbnails
        peekWidth: Theme.card("S")
        peekHeight: Math.min(Theme.px(34) + windows.length * rowHeight + Theme.px(8), roomHeight)
        fullWidth: Theme.card(columns === 3 ? "L" : columns === 2 ? "M" : "S")
        readonly property int tileRows: Math.ceil(tiled.length / columns)
        fullHeight: Math.min(Theme.px(34) + (tileRows ? tileRows * tileHeight + (tileRows - 1) * gap : 0)
                    + (tileRows && listed.length ? gap : 0) + listed.length * rowHeight + Theme.px(8), roomHeight)
        // a window as a row: its app's icon and its title; a click goes to it
        Component {
            id: windowRow
            Rectangle {
                id: wrow
                required property var modelData
                readonly property string icon: root.iconOf(modelData)
                width: parent?.width ?? 0; height: ws.rowHeight; radius: Theme.px(8)
                color: wm.containsMouse ? Theme.bgRaised : "transparent"
                Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
                Rectangle {   // the app's icon on a tile, like the power card's rows
                    x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                    width: Theme.px(26); height: Theme.px(26); radius: Theme.px(7)
                    color: Theme.bgHigh
                    IconImage {
                        visible: wrow.icon !== ""
                        anchors.centerIn: parent
                        implicitSize: Theme.px(18)
                        source: wrow.icon
                    }
                    Glyph {    // no icon for it: the app glyph
                        visible: wrow.icon === ""
                        anchors.centerIn: parent
                        text: Theme.icon("app")
                        color: Theme.textSoft
                    }
                }
                Text {
                    x: Theme.px(44); width: parent.width - x - Theme.px(8)
                    anchors.verticalCenter: parent.verticalCenter
                    text: wrow.modelData.title || root.appOf(wrow.modelData)
                    elide: Text.ElideRight
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                MouseArea {
                    id: wm
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: { ws.close(); root.focusWindow(wrow.modelData) }
                }
            }
        }
        peekView: Component { Item {
            width: ws.peekWidth; height: ws.peekHeight
            CardHeading { pill: ws; text: Language.t("workspaces.workspace", { short_name: ws.shortName }) }   // beside the box's tabs
            // more windows than a small screen holds: the rows scroll (the wheel; the keyboard keeps its row in view)
            Flickable {
                id: scroller
                x: Theme.px(8); y: Theme.px(34)
                width: parent.width - Theme.px(16)
                height: Math.min(rows.implicitHeight, ws.roomHeight - y - Theme.px(8))
                contentWidth: width; contentHeight: rows.implicitHeight
                interactive: contentHeight > height
                clip: interactive
                boundsBehavior: Flickable.StopAtBounds
                CardList {   // its windows, ↑/↓ (elements/CardNavigation.js)
                    id: rows
                    width: scroller.width
                    spacing: 0
                    announcePosition: true
                    Repeater { model: ws.windows; delegate: windowRow }
                }
            }
        } }
        fullView: root.thumbnails ? thumbView : null
        Component { id: thumbView; Item {
            width: ws.fullWidth; height: ws.fullHeight
            CardHeading { pill: ws; text: Language.t("workspaces.workspace", { short_name: ws.shortName }) }
            // taller than a small screen: the tiles and rows scroll (the wheel; the keyboard keeps its stop in view)
            Flickable {
                id: scroller
                x: Theme.px(8); y: Theme.px(34)
                width: parent.width - Theme.px(16)
                height: Math.min(tiles.implicitHeight, ws.roomHeight - y - Theme.px(8))
                contentWidth: width; contentHeight: tiles.implicitHeight
                interactive: contentHeight > height
                clip: interactive
                boundsBehavior: Flickable.StopAtBounds
                CardList {   // the tiles (arrows), then the rows (↑/↓) (elements/CardNavigation.js)
                    id: tiles
                    width: scroller.width
                    spacing: 0
                    CardGrid {
                        columns: ws.columns
                        spacing: ws.gap
                        bottomPadding: ws.listed.length ? ws.gap : 0
                        Repeater {
                            // (a ScriptModel keeps the tiles that stay, and their pictures: a plain list made
                            // every tile anew on any change, each asking Hyprland for a new picture, and a
                            // picture asked of a window closing that moment killed the bar's Wayland connection)
                            model: ScriptModel { values: ws.tiled }
                            delegate: Rectangle {
                                id: tile
                                required property var modelData
                                readonly property string icon: root.iconOf(modelData)
                                width: ws.tileWidth; height: ws.tileHeight; radius: Theme.px(8)
                                color: tm.containsMouse ? Theme.bgRaised : Theme.bgHigh
                                Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
                                Item {   // the picture, fitted into its 16:10 place (letterboxed)
                                    id: frame
                                    x: Theme.px(4); y: Theme.px(4)
                                    width: parent.width - Theme.px(8); height: ws.shotHeight - Theme.px(4)
                                    clip: true
                                    ScreencopyView {
                                        id: shot
                                        readonly property real ratio: hasContent && sourceSize.width > 0 ? sourceSize.height / sourceSize.width : 10 / 16
                                        anchors.centerIn: parent
                                        width: Math.min(frame.width, frame.height / ratio)
                                        height: width * ratio
                                        captureSource: tile.modelData.wayland ?? null
                                        live: false
                                        constraintSize: Qt.size(frame.width, frame.height)
                                    }
                                    Glyph {    // no picture (yet): the app's sign
                                        visible: !shot.hasContent
                                        anchors.centerIn: parent
                                        text: Theme.icon("app")
                                        color: Theme.textFaint
                                    }
                                }
                                IconImage {
                                    id: ticon
                                    visible: tile.icon !== ""
                                    x: Theme.px(8); y: ws.shotHeight + Math.round((Theme.px(30) - height) / 2)
                                    implicitSize: Theme.px(16)
                                    source: tile.icon
                                }
                                Text {
                                    x: tile.icon !== "" ? Theme.px(30) : Theme.px(8)
                                    width: parent.width - x - Theme.px(8)
                                    y: ws.shotHeight; height: Theme.px(30)
                                    verticalAlignment: Text.AlignVCenter
                                    text: tile.modelData.title || root.appOf(tile.modelData)
                                    elide: Text.ElideRight
                                    color: Theme.text
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                }
                                MouseArea {
                                    id: tm
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: { ws.close(); root.focusWindow(tile.modelData) }
                                }
                            }
                        }
                    }
                    Repeater { model: ws.listed; delegate: windowRow }
                }
            }
        } }
    }
}
