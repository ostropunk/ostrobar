import QtQuick
import Quickshell
import Quickshell.Services.SystemTray
import qs.elements

// The system tray as button pills, one per icon — put it in any PillBox (which hides
// itself while the tray is empty). Left click activates, middle = secondary action, right
// (or left on menu-only items) opens the app's menu under the icon.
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
            else if (modelData.hasMenu && box) {
                const p = item.mapToItem(null, 0, item.height);
                modelData.display(box.window, p.x, p.y + 10);
            }
        }
    }
}
