import QtQuick

// The boxes of one of the bar's rows as a model for its Repeater, kept in step with `specs` (a row of
// Config.layoutFor) one box at a time: a box whose spec is the same stays, an open card with it, and only
// one that changed is made anew. (A plain list as the model made the whole row anew: ⚙ closed itself when
// a setting of a pill beside it was changed there. A ScriptModel puts another spec into a box that stays,
// and a ConfigBox makes its pills once: it went on showing the old ones.)
//     RowBoxes { id: leftBoxes; specs: win.layout.left }
//     Repeater { model: leftBoxes.list; delegate: ConfigBox { required property string spelled; spec: JSON.parse(spelled); … } }
QtObject {
    id: root
    property var specs: []
    property ListModel list: ListModel {}       // [{ key, spelled }]: spelled, the spec as JSON; key, it and its number among those alike
    property int changes: 0                     // counts the changes (a move changes no count of the Repeater's)
    signal changed()                            // the list is in step again

    onSpecsChanged: sync()
    Component.onCompleted: sync()
    function sync() {
        const seen = {};
        const want = (specs ?? []).map(s => {
            const spelled = JSON.stringify(s);
            seen[spelled] = (seen[spelled] ?? 0) + 1;
            return { key: seen[spelled] + " " + spelled, spelled: spelled };
        });
        const keys = new Set(want.map(w => w.key));
        let touched = false;
        for (let i = list.count - 1; i >= 0; i--) if (!keys.has(list.get(i).key)) { list.remove(i); touched = true }
        want.forEach((w, i) => {
            let at = i;
            while (at < list.count && list.get(at).key !== w.key) at++;
            if (at === i && i < list.count) return;
            if (at < list.count) list.move(at, i, 1); else list.insert(i, w);
            touched = true;
        });
        if (touched) { changes++; changed() }
    }
}
