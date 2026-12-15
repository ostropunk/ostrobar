import QtQuick
import Quickshell
import Quickshell.Widgets
import Quickshell.Services.SystemTray
import qs.elements

// The system tray, one pill per icon: put it in any PillBox (which hides itself while the tray is
// empty). Left click: the app's action (on a menu-only icon, its menu); middle: its second action;
// right click (or Enter with the keyboard): the app's menu, drawn by the bar in a card of its own (as
// ⏻'s): its entries, their check marks, a submenu as a second level with Back, the arrows to move.
// So the menu has the bar's look and keys, and opens where the bar's cards do (a side bar's: beside
// it at the icon). Hovering opens nothing; on a side bar an icon doesn't fold out either.
Repeater {
    id: root
    // nm-applet and blueman keep running (they handle password and pairing prompts),
    // but the bar has its own network and bluetooth pills instead of their icons
    property var hiddenIds: ["nm-applet", "blueman"]
    model: SystemTray.items.values.filter(i => !hiddenIds.includes(i.id))
    delegate: CardPill {
        objectName: "tray"
        id: item
        required property var modelData
        accessibleName: modelData.tooltipTitle || modelData.title || modelData.id
        acceptedButtons: Qt.LeftButton | Qt.RightButton | Qt.MiddleButton
        folds: false
        clickStop: true
        // some apps (dropbox…) send "name?path=/dir" instead of a themed icon
        readonly property string image: {
            const ic = modelData.icon;
            if (!ic.includes("?path=")) return ic;
            const [name, path] = ic.split("?path=");
            const n = name.slice(name.lastIndexOf("/") + 1);
            return Quickshell.iconPath(n, true) || `file://${path}/hicolor/16x16/status/${n}.png`;
        }
        // a themed icon no installed icon theme has (Qt would draw a magenta square): the app glyph
        readonly property bool imageMissing: image.startsWith("image://icon/") && Quickshell.iconPath(image.slice(13).split("?")[0], true) === ""
        readonly property int imageSize: Theme.px(14)
        opacity: modelData.status === Status.Passive ? 0.6 : 1
        tabInset: Theme.space(1)
        // (the image's room whatever stands in it, so a row of them is evenly spaced, along a side bar too)
        tabWidth: imageSize + 2 * tabInset
        // the apps draw their icons for the system's icon theme (light icons for a dark one), not
        // for the bar's: a light bar theme puts a darker backing behind them (themes/light.json)
        PillTheme { id: look; name: "tray" }
        tab: Item {
            implicitWidth: item.imageSize; implicitHeight: item.imageSize
            width: implicitWidth; height: implicitHeight
            y: Math.round((parent.height - height) / 2)
            Rectangle {
                anchors.centerIn: parent
                width: Theme.px(20); height: Theme.px(20); radius: Theme.px(5)
                color: look.color("iconBg")
            }
            IconImage {     // (its own size, not its parent's: a side bar's tab is squeezed while it moves)
                visible: !item.imageMissing
                anchors.centerIn: parent
                implicitSize: item.imageSize
                source: item.image
            }
            Glyph {
                visible: item.imageMissing
                anchors.centerIn: parent
                text: Theme.icon("app")
                color: item.tabHovered ? Theme.buttonText : Theme.text
            }
        }
        onClicked: m => {
            m.accepted = true;      // (the menu opens on a right click only, below)
            if (m.button === Qt.MiddleButton) modelData.secondaryActivate();
            else if (m.button === Qt.LeftButton && !modelData.onlyMenu) modelData.activate();
            else if (modelData.hasMenu) { if (item.pinned) item.close(); else item.pin() }
        }

        // ── the app's menu ──
        // where in it: the submenus opened, from the top ([] the menu itself); the last one shows
        property var path: []
        onOpenChanged: if (!open) path = []
        QsMenuOpener { id: top; menu: item.modelData.menu }
        QsMenuOpener { id: sub; menu: item.path.length ? item.path[item.path.length - 1] : null }
        readonly property var entries: (path.length ? sub.children : top.children)?.values ?? []
        readonly property int rowHeight: Theme.px(32)
        readonly property int lineHeight: Theme.px(9)
        // an entry's words: its mnemonics' underscores gone ("_Quit" → "Quit", "__" → "_")
        function words(t) { return String(t ?? "").replace(/__/g, "\u0000").replace(/_/g, "").replace(/\u0000/g, "_") }
        function run(e) {
            if (!e || !e.enabled || e.isSeparator) return;
            if (e.hasChildren) { path = path.concat([e]); return }
            e.triggered();
            close();
        }
        function back() { path = path.slice(0, -1) }
        // Esc steps back out of a submenu first (BarNav.qml's keyboard navigation asks)
        function navBack() { if (!path.length) return false; back(); return true }
        onKeyPressed: e => {
            if ((e.key === Qt.Key_Escape || e.key === Qt.Key_Left || e.key === Qt.Key_Backspace) && path.length) { back(); e.accepted = true }
        }

        fullWidth: Theme.card("XS")
        fullHeight: Theme.px(34) + (path.length ? rowHeight : 0)
                    + entries.reduce((h, e) => h + (e.isSeparator ? lineHeight : rowHeight), 0) + Theme.px(10)
        // (an app without a menu: no card; Enter is then a click, its action)
        fullView: modelData.hasMenu ? menuView : null
        Component { id: menuView; Item {
            width: item.fullWidth; height: item.fullHeight
            CardHeading { pill: item; text: item.path.length ? item.words(item.path[item.path.length - 1].text) : item.accessibleName }
            CardList {     // the entries, ↑/↓ (elements/CardNavigation.js)
                x: Theme.px(8); y: Theme.px(34)
                width: parent.width - Theme.px(16)
                spacing: 0
                Rectangle {     // (in a submenu) back to the menu above
                    visible: item.path.length > 0
                    width: parent.width; height: visible ? item.rowHeight : 0; radius: Theme.px(8)
                    color: bm.containsMouse ? Theme.bgRaised : "transparent"
                    Glyph { x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter; text: Theme.icon("chevronLeft"); color: Theme.textDim }
                    Text {
                        x: Theme.px(34); anchors.verticalCenter: parent.verticalCenter
                        text: Language.t("tray.back")
                        color: Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                    }
                    MouseArea { id: bm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: item.back() }
                }
                Repeater {
                    model: item.entries
                    delegate: Item {
                        id: erow
                        required property var modelData
                        readonly property var e: modelData
                        width: parent.width; height: e.isSeparator ? item.lineHeight : item.rowHeight
                        Rectangle {     // a separator: a line
                            visible: erow.e.isSeparator
                            anchors.verticalCenter: parent.verticalCenter
                            x: Theme.px(8); width: parent.width - Theme.px(16); height: 1
                            color: Theme.border
                        }
                        Rectangle {
                            visible: !erow.e.isSeparator
                            anchors.fill: parent; radius: Theme.px(8)
                            color: em.containsMouse && erow.e.enabled ? Theme.bgRaised : "transparent"
                            // a check mark, or a radio's dot, where it's on
                            Glyph {
                                x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                                visible: erow.e.buttonType !== QsMenuButtonType.None && erow.e.checkState === Qt.Checked
                                text: erow.e.buttonType === QsMenuButtonType.RadioButton ? "●" : Theme.icon("check")
                                color: Theme.accent
                            }
                            IconImage {
                                visible: erow.e.buttonType === QsMenuButtonType.None && erow.e.icon !== ""
                                x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                                implicitSize: Theme.px(16)
                                source: erow.e.icon
                            }
                            Text {
                                x: Theme.px(34); anchors.verticalCenter: parent.verticalCenter
                                width: parent.width - x - Theme.px(28)
                                elide: Text.ElideRight
                                text: item.words(erow.e.text)
                                color: erow.e.enabled ? Theme.text : Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("body")
                            }
                            Glyph {     // a submenu
                                visible: erow.e.hasChildren
                                anchors.right: parent.right; anchors.rightMargin: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                                text: Theme.icon("chevronRight"); color: Theme.textDim
                            }
                            MouseArea {
                                id: em
                                anchors.fill: parent
                                enabled: erow.e.enabled
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: item.run(erow.e)
                            }
                        }
                    }
                }
            }
        } }
    }
}
