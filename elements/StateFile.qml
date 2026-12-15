import QtQuick
import Quickshell
import Quickshell.Io

// Saved state that survives restarts: a JSON file in the bar's state dir, read at start and written
// once shortly after a change (not on every property: a reload of a half-written file undid values
// set a moment later). No file yet (a first start) is fine: it's written then.
//     StateFile { name: "launcher.json"; JsonAdapter { id: cfg; property var recent: [] } }
// onLoaded / onLoadFailed of your own run as well (stateRead and the like).
FileView {
    id: f
    required property string name
    property bool writeMissing: true    // false: a missing file isn't written at once (you write it)
    property bool saveWhen: true        // false: changes aren't saved (yet), e.g. until read back
    property int saveDelay: 0           // ms after the last change
    function save() { saver.restart() }

    path: Paths.shellState(name)
    // written at once, not in the background: a write that ends reads the file back in, and a change made
    // while it was going on was lost, the bar's and the file's (tests/statefile_test.sh). Small files: 1 ms
    blockWrites: true
    printErrors: false     // (not there at first start: it's written then)
    onAdapterUpdated: saver.restart()
    // written once the failed load is over (from inside its handler, Quickshell drops an operation and warns)
    onLoadFailed: error => { if (writeMissing && error === FileViewError.FileNotFound) Qt.callLater(f.writeAdapter) }
    readonly property Timer saver: Timer {
        interval: f.saveDelay
        onTriggered: if (f.saveWhen) f.writeAdapter()
    }
}
