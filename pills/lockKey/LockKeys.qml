pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import qs.elements

// Num Lock and Caps Lock, for the lockKey box (one reader however many monitors).
Singleton {
    id: root

    // keyboard-state, from the keyboard LEDs in sysfs: two tiny file reads a second while a pill is
    // seen (asking hyprctl meant starting a process every second). The LED files are found at start,
    // and again when one can't be read (a keyboard reconnected under a new inputN) or none was found.
    property bool capsLock: false
    property bool numLock: false
    property string capsLed: ""
    property string numLed: ""
    Process {
        id: findLeds
        running: true
        command: ["sh", "-c", "ls -d /sys/class/leds/*::capslock /sys/class/leds/*::numlock 2>/dev/null"]
        stdout: StdioCollector {
            id: ledsOut
            onStreamFinished: {
                const paths = ledsOut.text.trim().split("\n");
                root.capsLed = paths.find(p => p.endsWith("::capslock")) ?? "";
                root.numLed = paths.find(p => p.endsWith("::numlock")) ?? "";
                root.recheck();     // (a keyboard came or went: can the bar still switch?)
            }
        }
    }
    FileView {
        id: capsFile
        path: root.capsLed ? root.capsLed + "/brightness" : ""
        onLoaded: root.capsLock = text().trim() !== "0"
        onLoadFailed: if (!findLeds.running) findLeds.running = true
    }
    FileView {
        id: numFile
        path: root.numLed ? root.numLed + "/brightness" : ""
        onLoaded: root.numLock = text().trim() !== "0"
        onLoadFailed: if (!findLeds.running) findLeds.running = true
    }
    // ── switching from the bar (scripts/lockkeys.py): only where the bar may press the key on the
    // keyboards (the installer's opt-in), and Caps Lock only while its key isn't remapped. Asked at
    // start, when Hyprland reloads its config (kb_options) and when the keyboards change
    property bool canSwitchNum: false
    property bool canSwitchCaps: false
    readonly property string script: Quickshell.shellPath("pills/lockKey/scripts/lockkeys.py")
    function recheck() { if (!checkProc.running) checkProc.running = true }
    Process {
        id: checkProc
        running: true
        command: ["python3", "-I", root.script, "check"]
        stdout: StdioCollector {
            onStreamFinished: {
                try { const r = JSON.parse(text); root.canSwitchNum = !!r.num; root.canSwitchCaps = !!r.caps }
                catch (e) { root.canSwitchNum = false; root.canSwitchCaps = false }
            }
        }
    }
    Connections {
        target: Hyprland
        function onRawEvent(ev) { if (ev.name === "configreloaded") root.recheck() }
    }
    // switch it; the lights are read again as soon as the key has been pressed
    function toggle(key) {
        if ((key === "caps" ? !canSwitchCaps : !canSwitchNum) || toggleProc.running) return;
        toggleProc.command = ["python3", "-I", script, "toggle", key];
        toggleProc.running = true;
    }
    Process {
        id: toggleProc
        onExited: { capsFile.reload(); numFile.reload() }
    }

    // The lights are read a second while a lockKey pill is seen (Seen.qml), and at once when one comes
    // into view. Each light found is read on its own: a keyboard with only one of the two (no
    // Num Lock light on many laptops and Apple keyboards) keeps that one up to date.
    Timer {
        interval: 1000; repeat: true; triggeredOnStart: true
        running: Seen.any("lockKey")
        onTriggered: root.tick()
    }
    property int ticks: 0
    function tick() {
        if (capsLed) capsFile.reload();
        if (numLed) numFile.reload();
        // no light at all (no keyboard yet): looked for every 10 s. One that goes (unplugged, back
        // under a new inputN) fails to load, and that looks for them again (onLoadFailed above).
        if (!capsLed && !numLed && !findLeds.running && ++ticks % 10 === 0) findLeds.running = true;
    }
}
