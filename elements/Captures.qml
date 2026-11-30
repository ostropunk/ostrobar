pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// What screen captures (screenshots, recordings, screen sharing) show of the bar (config.json
// "captures"): Hyprland's layer rule no_screen_share on the bar's layer ("ostrobar") and on the
// popups' ("ostrobar-popups": the notifications in a window of their own, only while the two
// differ; Bar.qml). Without the capture plugin (ostrobar-hyprland-capture) Hyprland paints a left-out
// layer black; with it, the layer is left out. Set at start, on a change, and again after every
// Hyprland config reload (which drops rules set at runtime).
Singleton {
    id: root
    readonly property bool bar: Config.captureBar
    readonly property bool notifications: Config.captureNotifications
    // the notifications in their own layer window: only when they and the bar differ
    readonly property bool splitPopups: bar !== notifications

    function rule(name, ns, hide) {
        return `hl.layer_rule({ name = "${name}", match = { namespace = "^${ns}$" }, no_screen_share = ${hide} })`;
    }
    // a change while the last one is still being set: set again once it's done (a Process already
    // running doesn't start over, and the newer state would be lost)
    function apply() { if (set.running) set.again = true; else set.running = true }
    Process {
        id: set
        property bool again: false
        command: ["hyprctl", "eval", root.rule("ostrobar-capture-bar", "ostrobar", !root.bar) + "\n"
                                     + root.rule("ostrobar-capture-popups", "ostrobar-popups", !root.notifications)]
        onExited: if (again) { again = false; running = true }
    }
    onBarChanged: apply()
    onNotificationsChanged: apply()
    Component.onCompleted: { apply(); ensure.running = true }
    Connections {
        target: Hyprland
        function onRawEvent(ev) { if (ev.name === "configreloaded") { root.apply(); root.recheck() } }
    }

    // the plugin (elements/scripts/capture-plugin.sh): at the start, built again if Hyprland changed
    // and loaded, when it's installed (./install.sh --capture); then whether it's there
    readonly property string script: Quickshell.shellPath("elements/scripts/capture-plugin.sh")
    property string plugin: ""          // missing | stale | built | loaded ("": not known yet)
    readonly property bool leavesOut: !bar || !notifications
    // the switches (All settings → Captures, the capture card): config "captures"
    function setNoBar(on) { Config.setMembers("captures", { noBar: on ? true : null }) }
    function setNoNotifications(on) { Config.setMembers("captures", { noNotifications: on ? true : null }) }
    function recheck() { if (status.running) status.again = true; else status.running = true }
    Connections { target: Installs; function onSetUpDone() { root.recheck() } }
    Process { id: ensure; command: ["sh", root.script, "ensure"]; onExited: root.recheck() }
    Process {
        id: status
        property bool again: false
        command: ["sh", root.script, "status"]
        stdout: StdioCollector { onStreamFinished: root.plugin = text.trim() }
        onExited: if (again) { again = false; running = true }
    }
}
