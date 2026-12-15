pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Services.Pipewire
import qs.elements

// The sound's on-screen indicator (elements/OnScreenIndicator.qml): where the bar can't be seen (a fullscreen
// window, a monitor without one, a mode with "bar": false), a change of the volume or a mute shows
// for a moment, only the one that changed: the output's, or the microphone's. Kept apart from the
// pill: made with the first sound pill, it goes on when the pills go (a mode without a bar).
// The pill's "osd" setting (false: off), wherever a sound pill is named.
Singleton {
    id: root
    readonly property var sink: Pipewire.defaultAudioSink
    readonly property var source: Pipewire.defaultAudioSource
    PwObjectTracker { objects: [root.sink, root.source].filter(n => n) }

    readonly property bool on: Config.settingsOf("sound").osd !== false
    // the output and the microphone whose levels have come: a device's first ones (the start, another
    // output chosen) aren't a change
    property var heardSink: null
    property var heardSource: null
    readonly property bool sinkReady: sink?.ready ?? false
    readonly property bool sourceReady: source?.ready ?? false
    onSinkChanged: Qt.callLater(hear)
    onSourceChanged: Qt.callLater(hear)
    onSinkReadyChanged: Qt.callLater(hear)
    onSourceReadyChanged: Qt.callLater(hear)
    Component.onCompleted: Qt.callLater(hear)
    function hear() { heardSink = sinkReady ? sink : null; heardSource = sourceReady ? source : null }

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
        if (!on || !(mic ? source && heardSource === source : sink && heardSink === sink)) return;
        const v = mic ? micVol : vol, off = mic ? micMuted : muted;
        const icon = mic ? Theme.icon(off ? "micOff" : "mic") : volIcon(v, off);
        OnScreenIndicator.show(icon, v, off ? Language.t("sound.muted") : Units.percent(v * 100), off);
    }
    onVolChanged: flash(false)
    onMutedChanged: flash(false)
    onMicVolChanged: flash(true)
    onMicMutedChanged: flash(true)
}
