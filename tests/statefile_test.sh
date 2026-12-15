#!/usr/bin/env bash
# elements/StateFile.qml: a change made while the one before it is being saved is kept (a write in the
# background read its file back in as it ended, over the newer change). Two changes a moment apart with
# the main thread busy in between, as when a theme is drawn, 40 times. A small config of its own in a
# temporary folder: the running bar isn't touched. Needs a Wayland session (the VM).
#     tests/statefile_test.sh
set -u
. "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
[ -n "${WAYLAND_DISPLAY:-}" ] || { echo "skip: no Wayland session"; exit 0; }
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
cp -r "$SHELL_DIR/elements" "$D/"
cat > "$D/shell.qml" <<'Q'
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements
ShellRoot {
    id: r
    property int lost: 0
    property int n: 0
    StateFile {
        name: "statefile-test.json"
        onLoaded: if (!r.n) go.start()
        onLoadFailed: if (!r.n) go.start()
        JsonAdapter { id: a; property string one: ""; property string two: "" }
    }
    Timer {
        id: go; interval: 50
        onTriggered: {
            if (r.n === 40) { console.info("TEST lost", r.lost, "of", r.n); Qt.quit(); return }
            r.n++; a.one = "a" + r.n; second.interval = r.n % 10; second.start();
        }
    }
    Timer { id: second; onTriggered: { const t = Date.now(); while (Date.now() - t < 30) {} a.two = "b" + r.n; look.start() } }
    Timer { id: look; interval: 120; onTriggered: { if (a.two !== "b" + r.n || a.one !== "a" + r.n) r.lost++; go.restart() } }
}
Q
said=$(XDG_STATE_HOME="$D/state" timeout 40 qs -p "$D" 2>&1 | grep -o 'TEST lost.*')
[ "$said" = "TEST lost 0 of 40" ] && { echo "ok   both changes kept, 40 times of 40"; exit 0; }
echo "FAIL ${said:-the test config gave no answer}"
exit 1
