pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import QtQuick.Effects
import Quickshell.Hyprland
import Quickshell.Services.Pipewire
import Quickshell.Wayland
import qs.elements

// Screenshots and screen recordings: scripts/capture.sh does the work (hyprshot, gpu-screen-recorder
// as the user unit ostrobar-recording); this starts it with the bar's words and folders and follows a
// recording through $XDG_RUNTIME_DIR/ostrobar-recording.json.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call capture shot area|window|screen
//   qs -p ~/.config/quickshell/ostrobar ipc call capture record      (start with the last choices / stop)
//   qs -p ~/.config/quickshell/ostrobar ipc call capture stop
//   qs -p ~/.config/quickshell/ostrobar ipc call capture replay | save | stream
// Hyprland's Print keys call these (and the script itself if the bar isn't running).
Singleton {
    id: root

    // its settings, read here (the same without the pill on the bar: config.json "services")
    readonly property var settings: Config.settingsOf("capture")
    readonly property string shotFolder: settings.shotFolder ?? ""     // "" = Pictures/<Screenshots>, Videos
    readonly property string videoFolder: settings.videoFolder ?? ""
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
    // the count-in: config.json "captures": "countIn" (Captures.qml)
    readonly property int countIn: Captures.countIn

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
        return Language.pad(Math.floor(s / 60)) + ":" + Language.pad(s % 60);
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

    // ── the replay buffer and live streaming (capture.sh replay / stream: user units ostrobar-replay and
    // ostrobar-stream, their state in $XDG_RUNTIME_DIR while they run) ──
    readonly property int replaySeconds: settings.replaySeconds ?? 30
    readonly property int streamBitrate: settings.streamBitrate ?? 6000
    property bool replaying: false
    property bool streaming: false
    property real streamStarted: 0
    readonly property string streamElapsed: {
        now;
        const s = Math.max(0, Math.floor((Date.now() - streamStarted) / 1000)), h = Math.floor(s / 3600);
        return (h ? h + ":" : "") + Language.pad(Math.floor(s / 60) % 60) + ":" + Language.pad(s % 60);
    }
    Timer { interval: 1000; repeat: true; running: root.streaming && !root.recording; onTriggered: root.now = Date.now() }
    FileView {
        path: root.runtime + "/ostrobar-replay.json"
        watchChanges: true; printErrors: false
        onFileChanged: reload()
        onLoaded: root.replaying = text().trim() !== ""
        onLoadFailed: root.replaying = false
    }
    FileView {
        path: root.runtime + "/ostrobar-stream.json"
        watchChanges: true; printErrors: false
        onFileChanged: reload()
        onLoaded: { try { root.streamStarted = JSON.parse(text()).started ?? 0; root.streaming = true } catch (e) { root.streaming = false } }
        onLoadFailed: root.streaming = false
    }
    // an address to stream to is kept (scripts/setup.py): only whether, never what (it holds the key).
    // (elements/scripts/secretservice.py has: never asks a locked keyring to unlock)
    property bool streamReady: false
    Process {
        id: streamCheck
        running: true
        command: ["python3", "-I", Quickshell.shellPath("elements/scripts/secretservice.py"), "has", "ostrobar-stream", "default"]
        onExited: code => root.streamReady = code === 0
    }
    function checkStream() { if (!streamCheck.running) streamCheck.running = true }
    // either ended by itself (a crash, the connection dropped): its state goes, the pill follows
    Process {
        id: units
        command: ["sh", "-c", 'for u in replay stream; do systemctl --user is-active --quiet ostrobar-$u || rm -f "$1/ostrobar-$u.json"; done', "sh", root.runtime]
    }
    Timer { interval: 5000; repeat: true; running: root.replaying || root.streaming; onTriggered: if (!units.running) units.running = true }
    onReplayingChanged: sayHere(replaying ? Language.t("capture.replay_buffer_on") : Language.t("capture.replay_buffer_off"))
    onStreamingChanged: sayHere(streaming ? Language.t("capture.live") : Language.t("capture.stream_ended"))

    function replayToggle() {
        // (through the screen picker while captures leave something out, as a stream: the folder then always
        // given, so the way is the 4th word)
        Quickshell.execDetached(words().concat(["sh", script, "replay", "toggle", String(replaySeconds), cfg.audio,
                                                home(videoFolder) || "", Captures.leavesOut ? "portal" : "screen"]));
    }
    function replaySave() { Quickshell.execDetached(words().concat(["sh", script, "replay", "save"])) }
    function streamToggle() {
        checkStream();
        // (as a recording of the screen: through the screen picker while captures leave something out,
        // so the bar stays out of the stream; the screen read directly always holds it)
        Quickshell.execDetached(words().concat(["sh", script, "stream", "toggle", cfg.audio, String(streamBitrate),
                                                Captures.leavesOut ? "portal" : "screen"]));
    }

    // ── doing ──
    function words() {
        return ["env", "OB_SAVED=" + Language.t("capture.screenshot_saved"), "OB_EDIT=" + Language.t("capture.edit"), "OB_FOLDER=" + Language.t("capture.open_folder"),
                "OB_OPEN=" + Language.t("capture.open"), "OB_RECORDED=" + Language.t("capture.recording_saved"), "OB_REC_FAILED=" + Language.t("capture.the_recording_failed"),
                "OB_SHOT_FAILED=" + Language.t("capture.the_screenshot_failed"),
                "OB_NO_SAVE=" + Language.t("capture.cant_save_in", { folder: "%1", setting: "%2" }),     // (capture.sh fills %1 %2)
                "OB_REPLAY_SAVED=" + Language.t("capture.replay_saved"), "OB_REPLAY_FAILED=" + Language.t("capture.the_replay_couldn_t_be_saved"),
                "OB_REPLAY_OFF=" + Language.t("capture.the_replay_buffer_isn_t_on"), "OB_STREAM_FAILED=" + Language.t("capture.the_stream_couldn_t_start"),
                "OB_STREAM_UNSET=" + Language.t("capture.no_address_to_stream_to_yet", { py: "python3 ~/.config/quickshell/ostrobar/pills/capture/scripts/setup.py" }),
                "OB_COUNT_IN=" + Captures.countIn];
    }
    function shot(mode) {
        const folder = home(shotFolder) || (picturesDir ? picturesDir + "/" + Language.t("capture.screenshots") : "");
        Quickshell.execDetached(words().concat(["sh", script, "shot", mode]).concat(folder ? [folder] : []));
    }
    function record(mode, audio) {
        if (counting) { answer("stop"); return }        // again during the count-in: cancelled
        if (mode) cfg.recMode = mode;
        if (audio) cfg.audio = audio;
        // the screen read directly holds the bar whatever Hyprland is told: while captures leave
        // something out, the screen is recorded through the screen picker (Hyprland's portal) instead
        const how = cfg.recMode === "screen" && Captures.leavesOut ? "portal" : cfg.recMode;
        Quickshell.execDetached(words().concat(["sh", script, "rec", recording ? "stop" : "start", how, cfg.audio])
                                .concat(videoFolder ? [home(videoFolder)] : []));
    }
    function home(p) { return p ? p.replace(/^~(?=\/|$)/, Quickshell.env("HOME")) : "" }
    function stop() {
        if (counting) answer("stop");
        else Quickshell.execDetached(words().concat(["sh", script, "rec", "stop"]));
    }

    // ── the count-in: the script waits (after the area or the pick) while a big number counts down
    // in the middle of the screen, then starts. Clicks go through it; record or stop again cancels ──
    property int countFrom: 0                   // the count-in going on (seconds; 0: none)
    property int remaining: 0                   // the number shown
    property string countScreen: ""             // where it shows: the monitor focused when it began
    readonly property bool counting: countFrom > 0
    // said to a screen reader, once (by the capture pill on that monitor): the count-in, each number,
    // a cancel, the recording's start (its end: the "Recording saved" notification)
    signal say(string text, string screen)
    signal toggleRequested()
    function sayHere(text) { say(text, counting ? countScreen : (Hyprland.focusedMonitor?.name ?? "")) }
    function startsIn(n) { return Language.t("capture.recording_starts_in_seconds", { count: n }) }
    onRecordingChanged: if (recording) sayHere(Language.t("capture.recording_started"))
    FileView {
        path: root.runtime + "/ostrobar-recording-count.json"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: {
            let n = 0;
            try { n = JSON.parse(text()).countIn ?? 0 } catch (e) {}
            if (n > 0 && !root.counting) {
                root.countScreen = Hyprland.focusedMonitor?.name ?? "";
                root.remaining = n;
                countTick.restart();
                root.countFrom = n;
                root.sayHere(root.startsIn(n));
            }
            root.countFrom = n;
        }
        onLoadFailed: root.countFrom = 0
    }
    onCountingChanged: if (!counting) countTick.stop()
    Timer {
        id: countTick
        interval: 1000; repeat: true
        onTriggered: {
            root.remaining -= 1;
            if (root.remaining > 0) root.sayHere(String(root.remaining));
            else { stop(); goLater.restart() }
        }
    }
    Timer { id: goLater; interval: 150; onTriggered: root.answer("go") }    // the number gone from the screen first
    // to the waiting script (a fifo: given up on after a moment if nobody reads it)
    function answer(word) {
        countTick.stop();
        if (word !== "go") { if (remaining > 0) sayHere(Language.t("capture.count_in_cancelled")); remaining = 0 }
        Quickshell.execDetached(["sh", "-c", '[ -p "$1" ] && timeout 2 sh -c \'echo "$2" > "$1"\' sh "$1" "$2"', "sh",
                                 runtime + "/ostrobar-recording-go", word]);
    }
    LazyLoader {
        active: root.counting && root.remaining > 0
        PanelWindow {
            id: countWin
            screen: Quickshell.screens.find(s => s.name === root.countScreen) ?? Quickshell.screens[0]
            WlrLayershell.layer: WlrLayer.Overlay           // over fullscreen windows
            WlrLayershell.namespace: "ostrobar-count-in"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            exclusionMode: ExclusionMode.Ignore
            anchors { top: true; bottom: true; left: true; right: true }
            color: "transparent"
            mask: Region {}                                 // clicks go through: get ready meanwhile

            // a digit 70 % of the screen's height (and "10" within 90 % of its width), in the bar's font
            FontMetrics { id: unit; font.family: Theme.font; font.weight: Font.Black; font.pixelSize: 100 }
            readonly property real size: Math.min(height * 0.7 / (unit.tightBoundingRect("0").height / 100),
                                                  width * 0.9 / (unit.advanceWidth("10") / 100))
            FontMetrics { id: atSize; font: number.font }
            Text {
                id: number
                text: root.remaining
                x: (parent.width - width) / 2
                // the digits' middle (not the line's) in the screen's middle
                y: parent.height / 2 - atSize.ascent - atSize.tightBoundingRect("0").y - atSize.tightBoundingRect("0").height / 2
                font.family: Theme.font; font.weight: Font.Black; font.pixelSize: countWin.size
                color: Theme.text
                visible: false                              // drawn by the shadow below
                Accessible.ignored: true                    // said by the capture pill (say)
                onTextChanged: pop.restart()
            }
            MultiEffect {       // the number, with a soft dark edge so it reads over anything
                id: shown
                source: number
                x: number.x; y: number.y; width: number.width; height: number.height
                shadowEnabled: true
                shadowColor: Theme.bgSolid
                shadowBlur: 1.0
                shadowScale: 1.04
                shadowOpacity: 0.9
                opacity: 0.92
                transform: Scale { id: grow; origin.x: shown.width / 2; origin.y: shown.height / 2 }
            }
            ParallelAnimation {   // each number arrives a little bigger and settles
                id: pop
                NumberAnimation { target: grow; properties: "xScale,yScale"; from: 1.12; to: 1; duration: Theme.ms(450); easing.type: Easing.OutCubic }
                NumberAnimation { target: shown; property: "opacity"; from: 0.35; to: 0.92; duration: Theme.ms(300) }
            }
            Component.onCompleted: pop.restart()
        }
    }

    // Pictures in the user's language (xdg-user-dir), once
    property string picturesDir: ""
    Process {
        running: true
        command: ["xdg-user-dir", "PICTURES"]
        stdout: StdioCollector { onStreamFinished: root.picturesDir = text.trim() }
    }

    // the last screenshot (for the card); forget (⚙ → Privacy): not shown any more
    function forget() {
        lastShot = "";
        Quickshell.execDetached(["rm", "-f", (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar" + "/last-shot"]);
    }
    property string lastShot: ""
    // whether that file is still there (it may have been moved or deleted since): the card shows it
    // only then, so an Image never asks for a missing file ("Cannot open" in the log). Checked by the
    // card when it opens and when a new shot comes while it's open
    property bool lastShotThere: false
    function checkLastShot() {
        lastShotThere = false;
        if (!lastShot) return;
        if (shotThere.running) { shotThere.again = true; return }
        shotThere.command = ["test", "-f", lastShot];
        shotThere.running = true;
    }
    Process {
        id: shotThere
        property bool again: false
        onExited: code => {
            if (again) { again = false; root.checkLastShot(); return }
            root.lastShotThere = code === 0;
        }
    }
    FileView {
        path: (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar/last-shot"
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: root.lastShot = text().trim()
    }

    IpcHandler {
        target: "capture"
        function toggle(): void { root.toggleRequested() }      // the card on the focused screen
        function shot(mode: string): void { if (["area", "window", "screen"].includes(mode)) root.shot(mode) }
        function record(): void { root.record("", "") }
        function stop(): void { root.stop() }
        // the replay buffer and the stream, as `notifs dnd`: over, set, or read; each answers "on" or "off" (what
        // was asked: the recorder starts a moment later; …State reads what runs)
        function replay(): string { return setReplay(!root.replaying) }
        function setReplay(on: bool): string { if (on !== root.replaying) root.replayToggle(); return on ? "on" : "off" }
        function replayState(): string { return root.replaying ? "on" : "off" }
        function save(): void { root.replaySave() }            // its last seconds into a file
        function stream(): string { return setStream(!root.streaming) }
        function setStream(on: bool): string { if (on !== root.streaming) root.streamToggle(); return on ? "on" : "off" }
        function streamState(): string { return root.streaming ? "on" : "off" }
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("capture", () => Language.t("capture.the_last_capture_shown_in_its"), () => { root.forget() }) }

}
