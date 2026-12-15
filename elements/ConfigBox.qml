import QtQuick
import Quickshell
// Every pill folder that's there (the bar's own and your own): Quickshell only finds (and
// hot-reloads) a folder that something imports, and an install holds only the pills its config
// uses, so the bar lists them in pillset/Imports.qml (elements/Pillset.qml, scripts/pillset.py).
import qs.pillset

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
        const py = PillFiles.isPythonPill(s.type);
        const c = py ? pythonPill : Qt.createComponent(PillFiles.pillPath(s.type));
        if (c.status !== Component.Ready) {
            console.warn(`config.json: no pill "${s.type}" (${c.errorString().trim()})`);
            Config.reportPill(s.type, c.errorString().trim());      // the load check's ⚠ box
            return null;
        }
        const settings = Object.assign({}, PillFiles.settings(s.type), s.props);
        // (the framework's, not the pill's: set on the pill once it's made, if it has it)
        const sideText = typeof settings.sideText === "boolean" ? settings.sideText : PillFiles.sideText(s.type);
        delete settings.sideText;
        const pill = addPill(c, py ? { type: s.type, settings: settings } : settings);
        if (!pill) { console.warn(`config.json: "${s.type}" couldn't be made`); Config.reportPill(s.type, "couldn't be made"); return null }
        if ("sideText" in pill) pill.sideText = sideText;
        pill.objectName = s.type;     // which pill it is (ipc call bar pills)
        if (s.anchor && !anchorPill) anchorPill = pill;
        if (s.yields) {
            if ("away" in pill) pill.away = Qt.binding(() => cb.rowBusy);
            else pill.shown = Qt.binding(() => !cb.rowBusy);
        }
        return pill;
    }
    // a pill folder with a pill.py instead of QML (PillFiles.isPythonPill)
    Component { id: pythonPill; PythonPill {} }
}
