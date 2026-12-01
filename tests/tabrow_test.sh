#!/usr/bin/env bash
# TabRow (elements/TabRow.qml) centres every part across its row, whether the part anchors itself
# or not, and again when the row's height changes. (Qt 6 reads an unset anchor line as set, so a
# check for "does it anchor itself" skipped them all once: the clock's time sat 2 px high.)
# Runs TabRow with qml6 offscreen, next to a stand-in Theme. Exit 1 on a part off centre.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
mkdir "$dir/el"
cp "$here/elements/TabRow.qml" "$dir/el/"
printf 'singleton Theme 1.0 Theme.qml\nTabRow 1.0 TabRow.qml\n' > "$dir/el/qmldir"
cat > "$dir/el/Theme.qml" <<'EOF'
pragma Singleton
import QtQuick
QtObject { readonly property int pillHeight: 24 }
EOF
cat > "$dir/main.qml" <<'EOF'
import QtQuick
import "el"
Item {
    width: 200; height: 40
    TabRow {
        id: row
        spacing: 4
        Rectangle { id: free; width: 10; height: 18 }                                     // no anchor
        Rectangle { id: held; width: 10; height: 14; anchors.verticalCenter: parent.verticalCenter }
        Rectangle { id: odd; width: 10; height: 9 }
    }
    property int step: 0
    function check(h) {
        let bad = 0;
        for (const [n, c] of [["free", free], ["held", held], ["odd", odd]]) {
            const want = Math.round((h - c.height) / 2);
            if (c.y !== want) { console.warn(`FAIL row ${h}: ${n} at y ${c.y}, want ${want}`); bad++ }
        }
        if (free.x !== 0 || held.x !== 14 || odd.x !== 28) { console.warn(`FAIL x: ${free.x} ${held.x} ${odd.x}`); bad++ }
        return bad;
    }
    Timer {
        interval: 50; running: true; repeat: true
        onTriggered: {
            if (step === 0) { if (check(24)) Qt.exit(1); row.height = 32; step = 1 }
            else { Qt.exit(check(32) ? 1 : 0) }
        }
    }
}
EOF
out=$(QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen timeout 20 qml6 "$dir/main.qml" 2>&1) && rc=0 || rc=$?
grep -E "FAIL|Error|error" <<<"$out" || true
if [ "$rc" = 0 ]; then echo "tabrow: every part centred"; else echo "tabrow: FAILED"; exit 1; fi
