pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Services.Mpris
import qs.pills.clock

// What happens when a timer or alarm goes off:
//   • anything playing (MPD, a browser video …) is paused
//   • the clock widget opens its timer/alarm tab on the focused monitor with close / restart
//   • nothing pressed for 60 s → the ring stops and the panel closes; music stays paused
//   • music resumes only on close/confirm or restart (panel, pill, or the notification buttons)
Singleton {
    id: root

    property bool active: false
    property string kind: ""                 // "timer" | "alarm": the last to ring (its tab opens)
    property var pausedPlayers: []           // what we paused, to resume later
    property real startedAt: 0
    readonly property int timeoutSec: 60
    property real now: Date.now()
    Timer { interval: 500; repeat: true; running: root.active; onTriggered: root.now = Date.now() }
    readonly property int secondsLeft: active ? Math.max(0, Math.ceil((startedAt + timeoutSec * 1000 - now) / 1000)) : 0

    signal openPanel(string kind)            // ClockPill on the focused monitor opens itself
    signal closePanel()

    function start(k) {
        // pause everything that's playing (only the first time, if a second ring overlaps)
        if (!active) {
            const playing = Mpris.players.values.filter(p => p.isPlaying && p.canPause);
            for (const p of playing) p.pause();
            pausedPlayers = playing;
        }
        kind = k;
        active = true;
        startedAt = Date.now();
        now = startedAt;
        timeout.restart();
        openPanel(k);
    }

    // Every answer is for all that rings now: a timer and an alarm going off together both stop
    // (asked of each, not of `kind`, which only knows the last one)
    function stopRinging() {
        if (Countdown.finished) Countdown.dismiss();
        if (Alarm.ringing) Alarm.stop();
    }
    function resumeMusic() {
        for (const p of pausedPlayers) if (p && p.canPlay) p.play();
        pausedPlayers = [];
    }
    function finish() { active = false; kind = ""; timeout.stop(); closePanel() }

    // ✓ close / confirm
    function confirm() {
        if (!active) return;
        stopRinging();
        resumeMusic();
        finish();
    }
    // ↻ restart: the timer runs again with the same duration, an alarm snoozes 5 min
    function restart() {
        if (!active) return;
        if (Countdown.finished) { Countdown.reset(); Countdown.start() }
        if (Alarm.ringing) Alarm.snooze();
        resumeMusic();
        finish();
    }

    // 60 s without an answer: stop ringing, close, keep the music paused
    Timer {
        id: timeout
        interval: root.timeoutSec * 1000
        onTriggered: {
            root.stopRinging();
            root.pausedPlayers = [];
            root.finish();
        }
    }
}
