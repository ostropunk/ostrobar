import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland

// The "What's new" window: the changelog's new entries in full, over everything in the middle of the
// focused monitor, from the update notification's "What's new". elements/BarUpdates.qml loads it only
// while it shows (a LazyLoader with this file as its source: a type new in an update isn't found by a
// hot reload that comes before its file, so BarUpdates doesn't name it) and sets title, text, offerUpdate.
//   Esc or Close: away. Enter: Update when it offers one, else away. ↑ ↓ PgUp PgDn Home End: scroll.
//   A link: a web page in the browser, a doc of the bar's in what opens Markdown files.
// A screen reader hears the title and the whole text when it opens.
PanelWindow {
    id: root
    property string title: ""
    property string text: ""            // the entries, as whatsnew.py writes them (Markdown)
    property bool offerUpdate: false    // an Update button: the update isn't in yet
    signal update
    signal dismissed                    // (PanelWindow has a closed of its own)
    function close() { dismissed() }

    // the changelog's Markdown (entries "- …", **bold**, `code`, [links](…)) as the little HTML Text
    // draws, links in the theme's colour (inline: Qt's Markdown, and here linkColor, leave them blue)
    function html(md) {
        const esc = s => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
        const inline = s => esc(s)
            .replace(/\*\*(.+?)\*\*/g, "<b>$1</b>")
            .replace(/`([^`]+)`/g, "<code>$1</code>")
            .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (m, t, u) => `<a href="${u.replace(/"/g, "&quot;")}" style="color:${Theme.accent}">${t}</a>`);
        return md.split(/\n\s*\n/).filter(e => e.trim())
            .map(e => "<p>• " + inline(e.replace(/^- /, "").split(/\s*\n\s*/).join(" ")) + "</p>").join("");
    }

    screen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0]
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "ostrobar-whatsnew"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
    exclusionMode: ExclusionMode.Ignore
    // no anchors: the middle of the screen
    implicitWidth: Math.min(Theme.card("M"), (screen?.width ?? 800) - Theme.space(10))
    implicitHeight: Math.min(box.wanted, (screen?.height ?? 600) * 0.7)
    color: "transparent"

    Rectangle {
        id: box
        anchors.fill: parent
        readonly property real pad: Theme.space(4)
        readonly property real wanted: pad * 3 + head.height + body.implicitHeight + buttons.height + Theme.space(3)
        radius: Theme.cardRadius
        color: Theme.bgSolid
        border.width: 1; border.color: Theme.border

        focus: true
        Accessible.role: Accessible.Dialog
        Accessible.name: root.title
        Accessible.description: body.plain
        Keys.onPressed: e => {
            const step = Theme.space(10);
            if (e.key === Qt.Key_Escape) root.close();
            else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) { if (root.offerUpdate) root.update(); root.close(); }
            else if (e.key === Qt.Key_Down) flick.scrollBy(step);
            else if (e.key === Qt.Key_Up) flick.scrollBy(-step);
            else if (e.key === Qt.Key_PageDown || e.key === Qt.Key_Space) flick.scrollBy(flick.height - step);
            else if (e.key === Qt.Key_PageUp) flick.scrollBy(-(flick.height - step));
            else if (e.key === Qt.Key_Home) flick.contentY = 0;
            else if (e.key === Qt.Key_End) flick.scrollBy(flick.contentHeight);
            else return;
            e.accepted = true;
        }
        Component.onCompleted: box.forceActiveFocus()

        Heading {
            id: head
            x: box.pad; y: box.pad
            width: box.width - 2 * box.pad
            text: root.title
            elide: Text.ElideRight
        }
        Flickable {
            id: flick
            x: box.pad; y: head.y + head.height + Theme.space(3)
            width: box.width - 2 * box.pad
            height: buttons.y - y - box.pad
            contentHeight: body.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            function scrollBy(d) { contentY = Math.max(0, Math.min(contentHeight - height, contentY + d)) }
            Text {
                id: body
                width: flick.width
                text: root.html(root.text)
                // for the screen reader: without Markdown's marks
                readonly property string plain: root.text.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/[*`]/g, "")
                textFormat: Text.RichText
                wrapMode: Text.Wrap
                color: Theme.text
                linkColor: Theme.accent
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
                onLinkActivated: url => { if (/^(https:|file:)/.test(url)) Qt.openUrlExternally(url) }
                HoverHandler { cursorShape: body.hoveredLink ? Qt.PointingHandCursor : Qt.ArrowCursor }
            }
        }
        Row {
            id: buttons
            anchors { right: parent.right; bottom: parent.bottom; margins: box.pad }
            spacing: Theme.space(2)
            ActionButton { label: Language.t("bar.close"); onClicked: root.close() }
            ActionButton {
                visible: root.offerUpdate
                accent: true
                label: Language.t("bar.update")
                onClicked: { root.update(); root.close() }
            }
        }
    }
}
