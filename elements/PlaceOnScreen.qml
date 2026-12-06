import QtQuick
import Quickshell
import Quickshell.Hyprland
import Quickshell.Wayland
import qs.elements

// Places things on the screen by hand: a sample card for each record (a pill's "placeable"
// setting, e.g. the notification streams), dragged or moved with the keys, over every screen.
// A record's "where": a word for its place on the bar (onBarValue; left out: the same) or { "screen": "focused" or a
// monitor's name, "corner": "top-left" … "bottom-right", "x", "y" } (px from that corner, inside
// the bar's reserved edge). Enter gives the records back with their new "where" (done), Esc
// leaves them (cancelled). Keys: Tab the next card, arrows move it (Shift: 1 px), S its screen,
// B back to the bar. Made by the settings pill (by its path: a new file in an update).
Scope {
    id: root
    property var records: []                // [{ name, where, … }] (set by whoever made it)
    property real cardWidth: Theme.px(380)
    property real cardHeight: Theme.px(64)
    property string onBarValue: ""          // a record's "where" for "on the bar" (the notifications': "bell")
    signal done(var records)
    signal cancelled

    readonly property string startScreen: Hyprland.focusedMonitor?.name ?? (Quickshell.screens[0]?.name ?? "")
    readonly property var screenChoices: ["focused"].concat(Quickshell.screens.map(s => s.name))
    readonly property var corners: ["top-left", "top-right", "bottom-left", "bottom-right"]
    // what's being placed: { name, onBar, screen, corner, x, y }
    property var drafts: []
    property int current: 0
    onRecordsChanged: {
        current = 0;
        drafts = Array.from(records ?? []).filter(r => r && typeof r === "object" && r.name).map((r, i) => {
            const w = r.where && typeof r.where === "object" ? r.where : null;
            return { name: String(r.name), onBar: !w, screen: typeof w?.screen === "string" && w.screen ? w.screen : "focused",
                     corner: corners.includes(w?.corner) ? w.corner : "top-right",
                     x: Number(w?.x) >= 0 ? Number(w.x) : Theme.px(12),
                     // (those on the bar so far: one under another, not all in one spot)
                     y: Number(w?.y) >= 0 ? Number(w.y) : Theme.px(12) + i * (cardHeight + Theme.px(8)) };
        });
    }
    function update(i, change) {
        const d = drafts.slice();
        d[i] = Object.assign({}, d[i], change);
        drafts = d;
    }
    function screenOf(d) { return d.screen === "focused" ? startScreen : d.screen }
    function finish() {
        done(Array.from(records ?? []).map(r => {
            const d = drafts.find(x => x.name === String(r?.name));
            if (!d) return r;
            const out = Object.assign({}, r);
            if (!d.onBar) out.where = { screen: d.screen, corner: d.corner, x: Math.round(d.x), y: Math.round(d.y) };
            else if (r.where && typeof r.where === "object") { if (onBarValue) out.where = onBarValue; else delete out.where }   // back on the bar (else as it was)
            return out;
        }));
    }
    function nextScreen(i) {
        const at = screenChoices.indexOf(drafts[i].screen);
        update(i, { screen: screenChoices[(at + 1) % screenChoices.length], onBar: false });
    }
    function cornerWord(c) {
        return c === "top-left" ? L.t("top left") : c === "bottom-left" ? L.t("bottom left") : c === "bottom-right" ? L.t("bottom right") : L.t("top right");
    }
    function spoken(d) {
        return d.onBar ? L.t("%1: on the bar", d.name)
                       : L.t("%1: %2, %3 from the side, %4 from the edge", d.name, cornerWord(d.corner), Math.round(d.x), Math.round(d.y));
    }

    Variants {
        model: Quickshell.screens
        delegate: PanelWindow {
            id: win
            required property var modelData
            screen: modelData
            anchors { top: true; bottom: true; left: true; right: true }
            exclusionMode: ExclusionMode.Normal         // inside the bar's reserved edge, as the things placed
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "ostrobar-place"
            WlrLayershell.keyboardFocus: modelData.name === root.startScreen ? WlrKeyboardFocus.Exclusive : WlrKeyboardFocus.None
            color: Qt.alpha(Theme.bgSolid, 0.45)

            Text {   // what to do
                anchors.centerIn: parent
                width: Math.min(parent.width - Theme.px(40), Theme.px(560))
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: L.t("Drag each card where it should show. Tab: the next · arrows: move (Shift: a little) · S: another screen · B: back on the bar · Enter: save · Esc: cancel")
                color: Theme.text
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            Item {
                anchors.fill: parent
                focus: true
                Keys.onPressed: e => {
                    const n = root.drafts.length;
                    if (!n) { if (e.key === Qt.Key_Escape) root.cancelled(); return }
                    const d = root.drafts[root.current], step = (e.modifiers & Qt.ShiftModifier) ? Theme.px(1) : Theme.px(10);
                    const right = d.corner.endsWith("right"), bottom = d.corner.startsWith("bottom");
                    if (e.key === Qt.Key_Tab || e.key === Qt.Key_Backtab) {
                        root.current = (root.current + (e.key === Qt.Key_Backtab ? n - 1 : 1)) % n;
                        win.Accessible.announce(root.spoken(root.drafts[root.current]), Accessible.Assertive);
                    }
                    else if (e.key === Qt.Key_Left) root.update(root.current, { onBar: false, x: Math.max(0, d.x + (right ? step : -step)) });
                    else if (e.key === Qt.Key_Right) root.update(root.current, { onBar: false, x: Math.max(0, d.x + (right ? -step : step)) });
                    else if (e.key === Qt.Key_Up) root.update(root.current, { onBar: false, y: Math.max(0, d.y + (bottom ? step : -step)) });
                    else if (e.key === Qt.Key_Down) root.update(root.current, { onBar: false, y: Math.max(0, d.y + (bottom ? -step : step)) });
                    else if (e.key === Qt.Key_S) root.nextScreen(root.current);
                    else if (e.key === Qt.Key_B) root.update(root.current, { onBar: true });
                    else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) root.finish();
                    else if (e.key === Qt.Key_Escape) root.cancelled();
                    else return;
                    e.accepted = true;
                }
            }

            Repeater {
                model: root.drafts.length
                delegate: Rectangle {
                    id: card
                    required property int index
                    readonly property var d: root.drafts[index] ?? ({})
                    readonly property bool here: root.screenOf(d) === win.modelData.name
                    readonly property bool atRight: (d.corner ?? "").endsWith("right")
                    readonly property bool atBottom: (d.corner ?? "").startsWith("bottom")
                    visible: here
                    width: root.cardWidth; height: root.cardHeight
                    // from its corner (dragging: where the pointer has it)
                    function placeX() { return atRight ? win.width - d.x - width : d.x }
                    function placeY() { return atBottom ? win.height - d.y - height : d.y }
                    x: placeX(); y: placeY()
                    radius: Theme.px(10)
                    color: Theme.bg
                    opacity: d.onBar ? 0.6 : 1
                    border.width: index === root.current ? Theme.px(2) : Theme.px(1)
                    border.color: index === root.current ? Theme.accent : Theme.border
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Button
                    Accessible.name: root.spoken(d)
                    Column {
                        x: Theme.space(3); anchors.verticalCenter: parent.verticalCenter
                        spacing: Theme.space(0.5)
                        Text { text: card.d.name ?? ""; color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true }
                        Text {
                            text: (card.d.onBar ? L.t("on the bar") : root.cornerWord(card.d.corner)) + "  ·  " + (card.d.screen === "focused" ? L.t("the focused screen") : card.d.screen)
                            color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                    }
                    MouseArea {
                        id: mouse
                        anchors.fill: parent
                        cursorShape: Qt.SizeAllCursor
                        drag.target: card
                        drag.minimumX: 0; drag.maximumX: win.width - card.width
                        drag.minimumY: 0; drag.maximumY: win.height - card.height
                        onPressed: root.current = card.index
                        // dropped: from the nearest corner
                        onReleased: {
                            const right = card.x + card.width / 2 > win.width / 2, bottom = card.y + card.height / 2 > win.height / 2;
                            root.update(card.index, { onBar: false, corner: (bottom ? "bottom" : "top") + "-" + (right ? "right" : "left"),
                                                      x: right ? win.width - card.x - card.width : card.x,
                                                      y: bottom ? win.height - card.y - card.height : card.y,
                                                      screen: card.d.screen === "focused" ? "focused" : win.modelData.name });
                            // (the drag set x and y by hand: from the place again)
                            card.x = Qt.binding(() => card.placeX());
                            card.y = Qt.binding(() => card.placeY());
                        }
                    }
                }
            }
        }
    }
}
