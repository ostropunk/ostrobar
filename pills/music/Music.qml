pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Mpris
import qs.elements

// One shared music model for every bar. Track info comes from MPRIS
// (works for any player); queue / playlists / modes come from MPD via rmpc.
Singleton {
    id: root

    // number of widgets currently hovered/expanded -> only poll MPD then
    property int watchers: 0
    signal toggleRequested()
    signal peekRequested()

    // the expanded player shows the queue and playlists beside the track (with MPD); the ≡ button
    // hides them. One choice for every bar, kept across restarts
    readonly property bool showQueue: prefs.showQueue
    function toggleQueue() { prefs.showQueue = !prefs.showQueue }
    StateFile {
        name: "music.json"
        JsonAdapter { id: prefs; property bool showQueue: true }
    }

    // ---------- player selection ----------
    function isMpdPlayer(p) { return (p.identity + " " + p.dbusName).toLowerCase().includes("mpd") }
    readonly property var player: {
        const ps = Mpris.players.values;
        return ps.find(p => p.isPlaying) ?? ps.find(p => isMpdPlayer(p)) ?? ps[0] ?? null;
    }
    readonly property bool isMpd: player !== null && isMpdPlayer(player)

    // ---------- track ----------
    readonly property string title: player?.trackTitle || Language.t("music.nothing_playing")
    readonly property string artist: player?.trackArtist ?? ""
    readonly property string album: player?.trackAlbum ?? ""
    readonly property string artUrl: player?.trackArtUrl ?? ""
    readonly property string year: {
        const d = player?.metadata?.["xesam:contentCreated"];
        return d ? String(d).slice(0, 4) : "";
    }
    readonly property string trackNo: String(player?.metadata?.["xesam:trackNumber"] ?? "")
    readonly property bool playing: player?.isPlaying ?? false
    // For MPD use its own elapsed/duration (MPRIS position can go stale after a
    // track change); between polls, count forward locally.
    property real now: Date.now()
    property real statusStamp: 0
    readonly property real mpdElapsed: secs(status.elapsed)
    readonly property real mpdDuration: secs(status.duration)
    readonly property bool mpdPlaying: status.state === "Play"
    readonly property real length: isMpd && mpdDuration > 0 ? mpdDuration : (player?.length ?? 0)
    readonly property real position: isMpd && statusStamp > 0
        ? Math.min(length, mpdElapsed + (mpdPlaying ? Math.max(0, now - statusStamp) / 1000 : 0))
        : (player?.position ?? 0)
    readonly property real progress: length > 0 ? Math.max(0, Math.min(1, position / length)) : 0

    // MPRIS position isn't pushed continuously; nudge it while playing
    Timer {
        running: root.playing
        interval: 1000; repeat: true; triggeredOnStart: true
        onTriggered: { root.now = Date.now(); root.player?.positionChanged() }
    }
    // keep MPD's clock in sync while playing, even when nobody is hovering
    Timer {
        running: root.playing && root.isMpd
        interval: 5000; repeat: true; triggeredOnStart: true
        onTriggered: root.refresh()
    }

    // ---------- MPD state (rmpc) ----------
    property var status: ({})
    property var queue: []
    property var playlists: []
    property int queueVersion: -1

    readonly property int currentPos: status.song ?? -1
    readonly property bool random: status.random ?? false
    readonly property bool repeat: status.repeat ?? false
    readonly property bool single: (status.single ?? "Off") !== "Off"
    readonly property bool consume: (status.consume ?? "Off") !== "Off"
    readonly property string lastPlaylist: status.lastloadedplaylist ?? ""
    readonly property int bitrate: status.bitrate ?? 0
    readonly property string audioFormat: {
        const a = (status.audio ?? "").split(":");
        if (a.length < 2) return "";
        return (Number(a[0]) / 1000).toString() + " kHz / " + a[1] + "-bit";
    }
    readonly property real queueDuration: queue.reduce((s, t) => s + t.duration, 0)

    function secs(d) { return d ? d.secs + d.nanos / 1e9 : 0 }

    Process {
        id: statusProc
        command: ["rmpc", "status"]
        stdout: StdioCollector {
            id: statusOut
            onStreamFinished: {
                try { root.status = JSON.parse(statusOut.text) } catch (e) { return }
                root.statusStamp = Date.now(); root.now = root.statusStamp;
                if (root.status.playlist !== root.queueVersion && !queueProc.running)
                    queueProc.running = true;
            }
        }
    }
    Process {
        id: queueProc
        command: ["rmpc", "queue"]
        stdout: StdioCollector {
            id: queueOut
            onStreamFinished: {
                try {
                    root.queue = JSON.parse(queueOut.text).map((s, i) => ({
                        pos: Number(s.metadata?.pos ?? i),
                        title: s.metadata?.title ?? s.file.split("/").pop(),
                        artist: s.metadata?.artist ?? "",
                        album: s.metadata?.album ?? "",
                        duration: root.secs(s.duration)
                    }));
                    root.queueVersion = root.status.playlist ?? -1;
                } catch (e) {}
            }
        }
    }
    Process {
        id: playlistsProc
        command: ["sh", "-c", "ls -1 \"$HOME/.config/mpd/playlists\" 2>/dev/null"]
        stdout: StdioCollector {
            id: plOut
            onStreamFinished: root.playlists = plOut.text.split("\n")
                .filter(l => l.endsWith(".m3u")).map(l => l.slice(0, -4))
        }
    }

    function refresh() {
        if (!isMpd) return;
        if (!statusProc.running) statusProc.running = true;
    }
    Timer {
        running: root.watchers > 0 && root.isMpd
        interval: 1500; repeat: true; triggeredOnStart: true
        onTriggered: root.refresh()
    }
    onWatchersChanged: if (watchers > 0 && !playlistsProc.running) playlistsProc.running = true
    Timer { id: refreshSoon; interval: 250; onTriggered: root.refresh() }
    Connections {
        target: root.player
        function onPostTrackChanged() { refreshSoon.restart() }
        function onIsPlayingChanged() { refreshSoon.restart() }
    }

    // ---------- actions ----------
    function rmpc(...args) { Quickshell.execDetached(["rmpc", ...args]); refreshSoon.restart() }
    function togglePlay() { player?.togglePlaying() }
    function next() { player?.next() }
    function previous() { player?.previous() }
    function seek(frac) {
        const t = Math.max(0, Math.min(1, frac)) * length;
        if (isMpd) rmpc("seek", String(Math.round(t)));
        else if (player?.canSeek) player.position = t;
    }
    function playPos(pos) { rmpc("play", String(pos)) }
    function toggleRandom()  { rmpc("togglerandom") }
    function toggleRepeat()  { rmpc("togglerepeat") }
    function toggleSingle()  { rmpc("togglesingle") }
    function loadPlaylist(name) {
        Quickshell.execDetached(["sh", "-c", 'rmpc clear && rmpc load "$1" && rmpc play 0', "sh", name]);
        refreshSoon.interval = 600; refreshSoon.restart(); refreshSoon.interval = 250;
    }

    function fmt(s) {
        s = Math.max(0, Math.floor(s));
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), ss = String(s % 60).padStart(2, "0");
        return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
    }

    // `qs -p ~/.config/quickshell/ostrobar ipc call music toggle`  (bind it to a key)
    IpcHandler {
        target: "music"
        function toggle(): void { root.toggleRequested() }
        function peek(): void { root.peekRequested() }
        // playing ⇄ paused, as `notifs dnd`: over, set, or read; each answers "playing", "paused" (what was
        // asked: the player says so a moment later) or "no player"
        function playPause(): string { return setPlaying(!root.playing) }
        function setPlaying(on: bool): string {
            if (!root.player) return "no player";
            if (on !== root.playing) root.togglePlay();
            return on ? "playing" : "paused";
        }
        function playState(): string { return !root.player ? "no player" : root.playing ? "playing" : "paused" }
        function next(): void { root.next() }
        function previous(): void { root.previous() }
    }
}
