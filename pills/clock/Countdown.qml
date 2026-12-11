pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements
import qs.pills.clock

// Kitchen timer for the clock. Shared by every bar.
// The bar rings it to the second; a systemd user timer (ostrobar-countdown) is set for the same end
// and rings it through scripts/alarm-fire.sh if the bar is down or was restarted meanwhile. Its state
// is saved (timer.json in the bar's state dir) and read back at start: a restart of the bar keeps a
// running or paused timer, in the pill and the clock panel.
Singleton {
    id: root

    property int duration: 25 * 60          // what the timer is set to (seconds)
    property int remainingIdle: duration    // remaining while paused / idle
    property bool running: false
    property bool finished: false           // rang, waiting to be dismissed
    property real endsAt: 0
    property real now: Date.now()

    // ───────── saved across restarts ─────────
    property bool restored: false               // (nothing is saved before it's been read back)
    StateFile {
        id: file
        name: "timer.json"
        blockLoading: true
        writeMissing: false
        saveWhen: root.restored
        onLoaded: root.restore()
        onLoadFailed: root.restored = true      // (none yet: a first start)
        JsonAdapter {
            id: saved
            property int duration: 25 * 60
            property int remainingIdle: 25 * 60
            property bool running: false
            property real endsAt: 0
        }
    }
    function restore() {
        if (restored) return;
        duration = saved.duration;
        remainingIdle = saved.remainingIdle;
        // still running: on to the same end (its systemd timer is set again for it); ended while the bar
        // was down: its systemd timer rang it, so it's back to its duration
        if (saved.running && saved.endsAt > Date.now() + 500) { endsAt = saved.endsAt; now = Date.now(); running = true }
        else if (saved.running) remainingIdle = duration;
        restored = true;
    }
    function save() {
        if (!restored) return;
        saved.duration = duration; saved.remainingIdle = remainingIdle; saved.running = running; saved.endsAt = endsAt;
        file.save();
    }
    onDurationChanged: save()
    onRemainingIdleChanged: save()
    onRunningChanged: save()
    onEndsAtChanged: save()

    readonly property int remaining: running ? Math.max(0, Math.ceil((endsAt - now) / 1000)) : remainingIdle
    readonly property bool paused: !running && !finished && remainingIdle !== duration
    readonly property bool active: running || paused || finished   // show it in the pill

    Timer {
        interval: 200; repeat: true
        running: root.running
        onTriggered: { root.now = Date.now(); if (root.remaining <= 0) root.ring() }
    }

    function setDuration(s) {
        duration = Math.max(0, Math.min(99 * 60 + 59, Math.round(s)));
        if (!running) { remainingIdle = duration; finished = false }
    }
    function adjust(delta) {
        if (running) { endsAt = Math.max(Date.now() + 1000, endsAt + delta * 1000); now = Date.now() }
        else if (paused) remainingIdle = Math.max(0, Math.min(99 * 60 + 59, remainingIdle + delta))
        else setDuration(duration + delta);
    }
    function start() {
        if (finished) dismiss();
        if (remainingIdle <= 0) return;
        now = Date.now();
        endsAt = now + remainingIdle * 1000;
        running = true;
    }
    function pause() { remainingIdle = remaining; running = false }
    function toggle() { running ? pause() : start() }
    function reset() { running = false; finished = false; remainingIdle = duration; sound.running = false }
    function dismiss() { finished = false; remainingIdle = duration; sound.running = false }

    function ring() {
        rungDue = dueS;
        running = false; remainingIdle = 0; finished = true;
        Quickshell.execDetached(["notify-send", "-u", "critical", "-a", "ostrobar", "-i", "alarm-symbolic",
                                 Language.t("clock.timer_finished"), Language.t("clock.timer_is_done", { duration: fmt(duration) })]);
        sound.running = true;
        Ringer.start("timer");      // pauses music, opens the panel, 60 s timeout
    }
    Process {   // alarm sound until confirmed / restarted / the 60 s timeout
        id: sound
        // pw-play runs in the background so stopping the loop (SIGTERM) also cuts the clip that's playing
        command: ["sh", "-c", "trap 'kill $p 2>/dev/null; exit 0' TERM; for i in $(seq 40); do pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga & p=$!; wait $p || sleep 1.5; done"]
    }

    // ───────── the systemd timer ─────────
    readonly property int dueS: running ? Math.ceil(endsAt / 1000) : 0   // what the unit is set to
    property int rungDue: 0
    onDueSChanged: syncUnit.restart()          // start, pause, reset, ±, rang: after it settles
    Timer {
        id: syncUnit
        interval: 300
        onTriggered: {
            if (unit.running) { restart(); return }
            unit.command = ["sh", "-c", `systemctl --user stop ostrobar-countdown.timer 2>/dev/null
                systemctl --user reset-failed ostrobar-countdown.service 2>/dev/null
                [ "$1" -gt "$(date +%s)" ] || exit 0
                exec systemd-run --user --quiet --collect --unit=ostrobar-countdown --description="ostrobar countdown" \
                    --on-calendar="$(date -d "@$1" '+%Y-%m-%d %H:%M:%S')" --timer-property=AccuracySec=1s \
                    /bin/sh "$2" "$3" "" timer countdown "$1" "$4"`,
                "sh", String(root.dueS), Quickshell.shellPath("pills/clock/scripts/alarm-fire.sh"), Quickshell.shellDir,
                Language.t("clock.timer_is_done", { duration: root.fmt(root.duration) })];
            unit.running = true;
        }
    }
    Process {
        id: unit
        stderr: SplitParser { onRead: line => console.warn("countdown unit:", line) }
    }
    // from the systemd timer: "ok" = the bar has it (rang or rings now); nothing = the bar doesn't
    // know this countdown (restarted since) → the script rings by itself
    function fire(due) {
        due = Number(due);
        if (running && due === dueS) { ring(); return "ok" }
        return due === rungDue ? "ok" : "";
    }

    function fmt(s) {
        s = Math.max(0, Math.round(s));
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), ss = String(s % 60).padStart(2, "0");
        return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${String(m).padStart(2, "0")}:${ss}`;
    }

    // qs -p ~/.config/quickshell/ostrobar ipc call timer start 10
    IpcHandler {
        target: "timer"
        function start(minutes: int): void { root.reset(); root.setDuration(minutes * 60); root.start() }
        // running ⇄ paused, as `notifs dnd`: over, set, or read; each answers "running", "paused" or "stopped"
        function toggle(): string { root.toggle(); return state() }
        function setRunning(on: bool): string { if (on !== root.running) root.toggle(); return state() }
        function state(): string { return root.running ? "running" : root.paused ? "paused" : "stopped" }
        function reset(): void { root.reset() }
        // from the countdown's systemd timer (scripts/alarm-fire.sh)
        function fire(id: string, due: string): string { return root.fire(due) }
    }
}
