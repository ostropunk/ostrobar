pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.Mpris
import qs.elements
import "players.js" as Players

// Audio bars for the cava pill: one cava (for every monitor), with a config of its own written to
// the state folder (your ~/.config/cava is left alone), printing numbers instead of drawing:
// `bars` values 0–100 per frame. It runs only while a player (MPRIS) on this computer is playing and a
// pill wants it (players.js: another device's players mirrored by KDE Connect don't count).
Singleton {
    id: root

    readonly property var settings: Config.settingsOf("cava")     // (read here, not handed over by the pill)
    readonly property int bars: Math.max(2, Math.min(64, settings.bars ?? 12))
    readonly property int framerate: Math.max(10, Math.min(60, settings.framerate ?? 30))
    readonly property bool seen: Seen.any("cava")     // a pill showing it (CavaPill's SeenBy)

    readonly property bool playing: Mpris.players.values.some(p => p.isPlaying && Players.playsHere(p.dbusName))
    readonly property bool running: playing && seen
    property var values: []                 // 0–1 per bar

    readonly property string configPath: Paths.shellState("cava.conf")
    readonly property string config: `[general]
bars = ${bars}
framerate = ${framerate}
autosens = 1
[input]
method = pipewire
source = auto
[output]
method = raw
raw_target = /dev/stdout
data_format = ascii
ascii_max_range = 100
bar_delimiter = 59
frame_delimiter = 10
channels = mono
[smoothing]
noise_reduction = 77
`
    FileView {
        id: confFile
        path: root.configPath
        printErrors: false
        onLoaded: if (text() === root.config) root.written = true; else setText(root.config)
        onLoadFailed: setText(root.config)
        onSaved: root.written = true
        onSaveFailed: error => console.warn(`cava: ${root.configPath} can't be written (${FileViewError.toString(error)})`)
    }
    // cava runs once its file holds the settings; new ones: written first, and cava started again
    property bool written: false
    onConfigChanged: { written = false; confFile.setText(config) }

    Process {
        id: proc
        running: root.running && root.written
        command: ["cava", "-p", root.configPath]
        stdout: SplitParser {
            onRead: line => {
                const v = line.split(";");
                const out = [];
                for (let i = 0; i < root.bars; i++) out.push(Math.min(1, (+v[i] || 0) / 100));
                root.values = out;
            }
        }
        onRunningChanged: if (!running) root.values = []
    }
}
