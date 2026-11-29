pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Services.Pipewire
import qs.elements

// The sound's on-screen indicator (elements/Osd.qml): where the bar can't be seen (a fullscreen
// window, a monitor without one, a mode with "bar": false), a change of the volume or a mute shows
// for a moment, only the one that changed: the output's, or the microphone's. Kept apart from the
// pill: made with the first sound pill, it goes on when the pills go (a mode without a bar).
// The pill's "osd" setting (false: off), wherever a sound pill is named.
Singleton {
    id: root
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var source: Pipewire.defaultAudioSource
    PwObjectTracker { objects: [root.sink, root.source].filter(n => n) }

    readonly property bool on: {
        Config.revision;
        const p = Config.pillsOnBar().find(x => x.type === "sound");
        return (p?.props?.osd ?? Config.pillSettings("sound").osd) !== false;
    }
    property bool ready: false              // not while it starts (the levels arrive then)
    Timer { running: true; interval: 3000; onTriggered: root.ready = true }

    readonly property real vol: sink?.audio?.volume ?? 0
    readonly property bool muted: sink?.audio?.muted ?? false
    readonly property real micVol: source?.audio?.volume ?? 0
    readonly property bool micMuted: source?.audio?.muted ?? false

    // the icon for a level (the pill's tab uses it too)
    function volIcon(v, muted) {
        if (muted || v <= 0.001) return Theme.icon("volumeMute");
        return v < 0.34 ? Theme.icon("volumeLow") : v < 0.67 ? Theme.icon("volumeMid") : Theme.icon("volumeHigh");
    }
    function flash(mic) {
        if (!on || !ready) return;
        const v = mic ? micVol : vol, off = mic ? micMuted : muted;
        const icon = mic ? Theme.icon(off ? "micOff" : "mic") : volIcon(v, off);
        Osd.show(icon, v, off ? L.t("Muted") : Math.round(v * 100) + " %", off);
    }
    onVolChanged: flash(false)
    onMutedChanged: flash(false)
    onMicVolChanged: flash(true)
    onMicMutedChanged: flash(true)
}
