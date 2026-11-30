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
    function apply() {
        set.command = ["hyprctl", "eval", rule("ostrobar-capture-bar", "ostrobar", !bar) + "\n"
                                          + rule("ostrobar-capture-popups", "ostrobar-popups", !notifications)];
        set.running = true;
    }
    Process { id: set }
    onBarChanged: apply()
    onNotificationsChanged: apply()
    Component.onCompleted: { apply(); ensure.running = true }
    Connections {
        target: Hyprland
        function onRawEvent(ev) { if (ev.name === "configreloaded") { root.apply(); status.running = true } }
    }

    // the plugin (elements/scripts/capture-plugin.sh): at the start, built again if Hyprland changed
    // and loaded, when it's installed (./install.sh --capture); then whether it's there
    readonly property string script: Quickshell.shellPath("elements/scripts/capture-plugin.sh")
    property string plugin: ""          // missing | stale | built | loaded ("": not known yet)
    readonly property bool leavesOut: !bar || !notifications
    // the switches (All settings → Captures, the capture card): config "captures"
    function setNoBar(on) { Config.setMembers("captures", { noBar: on ? true : null }) }
    function setNoNotifications(on) { Config.setMembers("captures", { noNotifications: on ? true : null }) }
    function recheck() { status.running = true }
    Connections { target: Installs; function onSetUpDone() { root.recheck() } }
    Process { id: ensure; command: ["sh", root.script, "ensure"]; onExited: status.running = true }
    Process {
        id: status
        command: ["sh", root.script, "status"]
        stdout: StdioCollector { onStreamFinished: root.plugin = text.trim() }
    }
}
