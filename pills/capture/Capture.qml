pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Pipewire
import qs.elements

// Screenshots and screen recordings: scripts/capture.sh does the work (hyprshot, gpu-screen-recorder
// as the user unit ostrobar-recording); this starts it with the bar's words and folders and follows a
// recording through $XDG_RUNTIME_DIR/ostrobar-recording.json.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call capture shot area|window|screen
//   qs -p ~/.config/quickshell/ostrobar ipc call capture record      (start with the last choices / stop)
//   qs -p ~/.config/quickshell/ostrobar ipc call capture stop
// Hyprland's Print keys call these (and the script itself if the bar isn't running).
Singleton {
    id: root

    property string shotFolder: ""          // the pill's settings ("" = Pictures/<Screenshots>, Videos)
    property string videoFolder: ""
    readonly property string script: Quickshell.shellPath("pills/capture/scripts/capture.sh")
    readonly property string runtime: Quickshell.env("XDG_RUNTIME_DIR") || "/run/user/1000"

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    // what the card last chose for a recording (kept): area | screen, and none | desktop | both
    StateFile {
        id: prefs
        name: "capture.json"
        JsonAdapter {
            id: cfg
            property string recMode: "area"
            property string audio: "desktop"
        }
    }
    property alias recMode: cfg.recMode
    property alias audio: cfg.audio

    // ── a recording going on ──
    property string recFile: ""
    property real recStarted: 0
    readonly property bool recording: recFile !== ""
    // the screen recorded or shared by another app (OBS, a call, the browser): Hyprland's portal
    // streams it through PipeWire as "xdph-streaming-…" while it does (cameras are other nodes)
    readonly property bool shared: Pipewire.nodes.values.some(n => /^xdph/i.test(n.name ?? "")
        || /^xdph/i.test(String(n.properties?.["node.name"] ?? "")))
    property real now: Date.now()
    Timer { interval: 1000; repeat: true; running: root.recording; onTriggered: { root.now = Date.now(); alive.running = true } }
    readonly property string elapsed: {
        const s = Math.max(0, Math.floor((now - recStarted) / 1000));
        return L.pad(Math.floor(s / 60)) + ":" + L.pad(s % 60);
    }
    FileView {
        id: recState
        path: root.runtime + "/ostrobar-recording.json"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: {
            try { const d = JSON.parse(text()); root.recFile = d.file ?? ""; root.recStarted = d.started ?? 0; root.now = Date.now() }
            catch (e) { root.recFile = "" }
        }
        onLoadFailed: root.recFile = ""
    }
    // the recorder ended by itself (a crash, the monitor gone): say so through stop, which cleans up
    Process {
        id: alive
        command: ["systemctl", "--user", "is-active", "--quiet", "ostrobar-recording"]
        onExited: code => { if (code !== 0 && root.recording) root.stop() }
    }

    // ── doing ──
    function words() {
        return ["env", "OB_SAVED=" + L.t("Screenshot saved"), "OB_EDIT=" + L.t("Edit"), "OB_FOLDER=" + L.t("Open folder"),
                "OB_OPEN=" + L.t("Open"), "OB_RECORDED=" + L.t("Recording saved"), "OB_REC_FAILED=" + L.t("The recording failed"),
                "OB_SHOT_FAILED=" + L.t("The screenshot failed"),
                "OB_NO_SAVE=" + L.t("Can't save in %1: give the capture pill another %2 in config.json")];
    }
    function shot(mode) {
        const folder = home(shotFolder) || (picturesDir ? picturesDir + "/" + L.t("Screenshots") : "");
        Quickshell.execDetached(words().concat(["sh", script, "shot", mode]).concat(folder ? [folder] : []));
    }
    function record(mode, audio) {
        if (mode) cfg.recMode = mode;
        if (audio) cfg.audio = audio;
        // the screen read directly holds the bar whatever Hyprland is told: while captures leave
        // something out, the screen is recorded through the screen picker (Hyprland's portal) instead
        const how = cfg.recMode === "screen" && Captures.leavesOut ? "portal" : cfg.recMode;
        Quickshell.execDetached(words().concat(["sh", script, "rec", recording ? "stop" : "start", how, cfg.audio])
                                .concat(videoFolder ? [home(videoFolder)] : []));
    }
    function home(p) { return p ? p.replace(/^~(?=\/|$)/, Quickshell.env("HOME")) : "" }
    function stop() { Quickshell.execDetached(words().concat(["sh", script, "rec", "stop"])) }

    // Pictures in the user's language (xdg-user-dir), once
    property string picturesDir: ""
    Process {
        running: true
        command: ["xdg-user-dir", "PICTURES"]
        stdout: StdioCollector { onStreamFinished: root.picturesDir = text.trim() }
    }

    // the last screenshot (for the card)
    property string lastShot: ""
    FileView {
        path: (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar/last-shot"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: root.lastShot = text().trim()
    }

    IpcHandler {
        target: "capture"
        function shot(mode: string): void { if (["area", "window", "screen"].includes(mode)) root.shot(mode) }
        function record(): void { root.record("", "") }
        function stop(): void { root.stop() }
    }
}
