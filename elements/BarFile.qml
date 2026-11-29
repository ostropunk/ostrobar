import QtQuick
import Quickshell.Io

// A file the bar reads and follows: its defaults, a language, a theme, a pill's settings or look.
// Read again when it changes. Right after a change the file can be caught halfway (git or an editor
// replacing it: gone for a moment, or half written), so a read that fails then is tried again a
// little later, a few times, before it counts. A missing file: `failed` only once the tries are used
// up. A half-written one: Config.parse(text, previous, what, file) asks it to retry() and stays
// quiet until then. A file that's missing or broken from the start isn't tried again (an optional
// file that isn't there costs nothing).
//   BarFile { path: …; onLoaded: x = Config.parse(text(), x, "what", this); onFailed: x = ({}) }
// Not onLoadFailed / onFileChanged of your own (this one's handle them): tests/files_test.py checks
// that the bar's files are read with it, and that.
FileView {
    id: f
    blockLoading: true
    watchChanges: true
    printErrors: false
    property int tries: 0
    property bool changing: false           // a change came a moment ago: a failed read is tried again
    signal failed(var error)                // it couldn't be read, for good
    onFileChanged: { tries = 0; changing = true; settled.restart(); reload() }
    onLoadFailed: err => { if (!retry()) failed(err) }
    // read it again a little later (true), unless it's had its tries or nothing changed (false)
    function retry() {
        if (!changing || tries >= 4) return false;
        tries++;
        again.interval = 150 * tries;
        again.restart();
        return true;
    }
    // (as properties: a FileView's children would be its adapter)
    property Timer again: Timer { onTriggered: f.reload() }
    property Timer settled: Timer { interval: 3000; onTriggered: f.changing = false }
}
