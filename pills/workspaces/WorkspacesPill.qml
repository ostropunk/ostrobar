import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Widgets
import qs.elements

// hyprland/workspaces as button pills, one per workspace — put it in any PillBox:
//   PillBox { WorkspacesPill {} }
// All outputs, named and special workspaces shown, waybar's icons. Scroll steps through the
// normal workspaces (no wraparound). special:music and special:signal have pills of their own
// (MusicClientPill, SignalPill), so they're left out here.
// Hovering a workspace that isn't on a screen shows what's open there (its windows: the app's icon
// and title; a click goes to one); "preview": false: no card.
Repeater {
    id: root
    property var hidden: ["special:music", "special:signal"]
    property bool preview: true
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

    model: sorted
    delegate: CardPill {
        id: ws
        objectName: "workspaces"
        required property var modelData
        readonly property string shortName: modelData.name.replace(/^special:/, "")
        // ⚠ something happened there (urgent window), ◉ shown on a monitor,
        // app icon for named workspaces, ◯ otherwise
        readonly property string glyph: modelData.urgent ? Theme.icon("warning")
                                      : modelData.active ? Theme.icon("workspaceShown")
                                      : Theme.icon("workspace." + shortName, Theme.icon("workspace"))   // a named one's own
        readonly property var windows: root.windowsOn(modelData)
        accessibleName: L.t("Workspace %1", shortName) + (modelData.urgent ? ", " + L.t("needs attention") : modelData.active ? ", " + L.t("shown") : "")
        tabInset: Theme.space(1)
        tabColor: modelData.urgent ? Theme.urgent : modelData.focused ? Theme.focused : "transparent"
        // (one on a screen is in view already; an empty one has nothing to show)
        canOpen: root.preview && !modelData.active && windows.length > 0
        tab: Glyph {
            y: Math.round((parent.height - implicitHeight) / 2)
            text: ws.glyph + " " + ws.shortName
            color: Theme.buttonText
            // scroll on the pill: the next / previous workspace (over the whole tab; inside the
            // text so it doesn't count in the tab's width)
            WheelArea {
                x: -ws.tabInset; y: -parent.y; width: ws.width; height: Theme.pillHeight
                z: 5
                onStep: dir => root.step(dir)
            }
        }
        onClicked: m => { m.accepted = true; ws.close(); root.focusWorkspace(modelData) }

        readonly property int rowHeight: Theme.px(36)
        peekWidth: Theme.card("S")
        peekHeight: Theme.px(34) + windows.length * rowHeight + Theme.px(10)
        peekView: Component { Item {
            width: ws.peekWidth; height: ws.peekHeight
            CardHeading { pill: ws; text: L.t("Workspace %1", ws.shortName) }   // beside the box's tabs
            CardList {   // its windows, ↑/↓ (elements/CardNav.js)
                x: Theme.px(8); y: Theme.px(34)
                width: parent.width - Theme.px(16)
                spacing: 0
                announcePosition: true
                Repeater {
                    model: ws.windows
                    delegate: Rectangle {
                        id: wrow
                        required property var modelData
                        readonly property string icon: root.iconOf(modelData)
                        width: parent.width; height: ws.rowHeight; radius: Theme.px(8)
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
            }
        } }
    }
}
