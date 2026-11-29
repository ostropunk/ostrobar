import QtQuick
import Quickshell
// Every pill folder. Quickshell only finds (and hot-reloads) a folder that something imports, so a
// new pill gets a line here; config.json then picks which ones are on the bar.
import qs.pills.battery
import qs.pills.bluetooth
import qs.pills.brightness
import qs.pills.calendar
import qs.pills.capture
import qs.pills.cava
import qs.pills.clock
import qs.pills.configCheck
import qs.pills.departures
import qs.pills.example
import qs.pills.launcher
import qs.pills.lockKey
import qs.pills.mail
import qs.pills.music
import qs.pills.musicClient
import qs.pills.network
import qs.pills.notification
import qs.pills.phone
import qs.pills.power
import qs.pills.settings
import qs.pills.signal
import qs.pills.sound
import qs.pills.system
import qs.pills.submap
import qs.pills.tray
import qs.pills.updates
import qs.pills.weather
import qs.pills.windowTitle
import qs.pills.workspaces
// your own pills (~/.config/ostrobar/pills): the bar lists them in userpills/Imports.qml (UserPills.qml)
import qs.userpills

// A PillBox built from config.json: its pills are made from their names, each with its settings
// (its <Name>Config.json's defaults, with config.json's values on top).
//   spec: { name: "lockKeys", grow, pills: [ { type: "lockKey", yields: false, props: { key: "num" } } ] }
// A pill with "yields" steps aside while another box in the same row is pinned open.
// An unknown pill name is logged and left out.
PillBox {
    id: cb
    required property var spec
    readonly property string name: spec.name ?? ""
    // the other boxes in the same row (for "yields")
    readonly property var siblings: parent ? [...parent.children].filter(k => k !== cb && k.spec !== undefined) : []
    readonly property bool rowBusy: siblings.some(p => p.pinned)
    // the pill set "anchor": true (the first one): the centre row centres its middle, not the box's
    property Item anchorPill: null
    // where that pill's middle is, from the box's left edge; -1: none (or it's hidden): the box's middle
    readonly property real anchorMid: anchorPill && anchorPill.visible && anchorPill.width > 0 ? anchorPill.x + anchorPill.width / 2 : -1

    Component.onCompleted: { for (const s of spec.pills ?? []) makePill(s) }
    // one pill from its entry ({ type, yields, props }), in this box; null if it can't be made.
    function makePill(s) {
        const py = Config.isPythonPill(s.type);
        const c = py ? pythonPill : Qt.createComponent(Config.pillPath(s.type));
        if (c.status !== Component.Ready) {
            console.warn(`config.json: no pill "${s.type}" (${c.errorString().trim()})`);
            Config.reportPill(s.type, c.errorString().trim());      // the load check's ⚠ box
            return null;
        }
        const settings = Object.assign({}, Config.pillSettings(s.type), s.props);
        const pill = addPill(c, py ? { type: s.type, settings: settings } : settings);
        if (!pill) { console.warn(`config.json: "${s.type}" couldn't be made`); Config.reportPill(s.type, "couldn't be made"); return null }
        pill.objectName = s.type;     // which pill it is (ipc call bar pills)
        if (s.anchor && !anchorPill) anchorPill = pill;
        if (s.yields) {
            if ("away" in pill) pill.away = Qt.binding(() => cb.rowBusy);
            else pill.shown = Qt.binding(() => !cb.rowBusy);
        }
        return pill;
    }
    // a pill folder with a pill.py instead of QML (Config.isPythonPill)
    Component { id: pythonPill; PythonPill {} }
}
