import QtQuick

// The mouse wheel on a pill's whole tab (volume, brightness, the next workspace), on any edge:
// declared anywhere in a tab, it moves itself into the pill's tab slot (CardPill / ButtonPill) and
// covers the pill; on a side bar the turned slot, so it's the same pill there. It doesn't count in the
// tab's size (`fillsTab`).
//     tab: [ TabRow { … }, TabWheel { onStep: dir => root.setVol(…) } ]
WheelArea {
    readonly property bool fillsTab: true
    property Item pill: null
    readonly property bool turned: (parent?.sideChars ?? 0) > 0
    Component.onCompleted: {
        let p = parent;
        while (p && p.sideChars === undefined) p = p.parent;
        if (p) { pill = p.parent; parent = p }
    }
    // (the slot sits at the tab's inset in the pill: back to the pill's own corner)
    x: turned ? 0 : -(parent?.x ?? 0)
    y: turned ? 0 : -(parent?.y ?? 0)
    width: turned ? (parent?.width ?? 0) : (pill?.width ?? 0)
    height: turned ? (parent?.height ?? 0) : (pill?.height ?? 0)
    z: 5
}
