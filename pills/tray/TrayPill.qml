import QtQuick
import Quickshell
import Quickshell.Services.SystemTray
import qs.elements

// The system tray as button pills, one per icon — put it in any PillBox (which hides
// itself while the tray is empty). Left click activates, middle = secondary action, right
// (or left on menu-only items) opens the app's menu: under the icon on a top bar, over it on a bottom
// bar, beside the bar on a side bar (from the icon's top down; in the bar's last section from its
// bottom up). It slides along the screen's edge rather than past it, its size kept.
// Known issue: on a right or bottom bar the menu doesn't show (one growing left or up from its anchor).
Repeater {
    id: root
    // nm-applet and blueman keep running (they handle password and pairing prompts),
    // but the bar has its own network and bluetooth pills instead of their icons
    property var hiddenIds: ["nm-applet", "blueman"]
    model: SystemTray.items.values.filter(i => !hiddenIds.includes(i.id))
    delegate: ButtonPill {
        objectName: "tray"
        id: item
        required property var modelData
        padding: Theme.space(1)
        accessibleName: modelData.tooltipTitle || modelData.title || modelData.id
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        // some apps (dropbox…) send "name?path=/dir" instead of a themed icon
        image: {
            const ic = modelData.icon;
            if (!ic.includes("?path=")) return ic;
            const [name, path] = ic.split("?path=");
            const n = name.slice(name.lastIndexOf("/") + 1);
            return Quickshell.iconPath(n, true) || `file://${path}/hicolor/16x16/status/${n}.png`;
        }
        opacity: modelData.status === Status.Passive ? 0.6 : 1
        // the apps draw their icons for the system's icon theme (light icons for a dark one), not
        // for the bar's: a light bar theme puts a darker backing behind them (themes/light.json)
        PillTheme { id: look; name: "tray" }
        Rectangle {
            z: -1
            anchors.centerIn: parent
            width: Theme.px(20); height: Theme.px(20); radius: Theme.px(5)
            color: look.color("iconBg")
        }
        onClicked: m => {
            if (m.button === Qt.MiddleButton) modelData.secondaryActivate();
            else if (m.button === Qt.LeftButton && !modelData.onlyMenu) modelData.activate();
            else if (modelData.hasMenu && box) item.openMenu();
        }
        QsMenuAnchor {
            id: menuAt
            menu: item.modelData.menu
            anchor.window: item.box?.window ?? null
            anchor.adjustment: PopupAdjustment.Slide
        }
        function openMenu() {
            const w = box.window, edge = w.edge, gap = Theme.space(2);
            // the icon and its box in the window (on a side bar the stage is turned: map the corners)
            const rectOf = it => {
                const a = it.mapToItem(null, 0, 0), b = it.mapToItem(null, it.width, it.height);
                return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), r: Math.max(a.x, b.x), b: Math.max(a.y, b.y) };
            };
            const r = rectOf(item), bx = rectOf(box);
            const up = w.sectionOf(box) === "end";
            let x, y, g;
            if (edge === "left" || edge === "right") {
                x = edge === "left" ? bx.r + gap : bx.x - gap;
                y = up ? r.b : r.y;
                g = (edge === "left" ? Edges.Right : Edges.Left) | (up ? Edges.Top : Edges.Bottom);
            } else {
                x = r.x;
                y = edge === "bottom" ? bx.y - gap : bx.b + gap;
                g = Edges.Right | (edge === "bottom" ? Edges.Top : Edges.Bottom);
            }
            // (the point inside the bar's window, as Wayland asks of a popup's anchor: at its edge the gap is
            // what's left between the box and the window's edge)
            x = Math.max(0, Math.min(w.width - 1, x)); y = Math.max(0, Math.min(w.height - 1, y));
            menuAt.anchor.rect = Qt.rect(Math.round(x), Math.round(y), 1, 1);
            menuAt.anchor.edges = Edges.Top | Edges.Left;
            menuAt.anchor.gravity = g;
            menuAt.open();
        }
    }
}
