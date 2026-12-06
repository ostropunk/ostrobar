pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// What screen captures (screenshots, recordings, screen sharing) show of the bar (config.json
// "captures"): Hyprland's layer rule no_screen_share on the bar's layer ("ostrobar") and on the
// popups' ("ostrobar-popups": the notifications in a window of their own, only while the two
// differ; Bar.qml), and on the layers pills add (setLayers: the notification streams placed on the
// screen, each seen or not by its own "captured"). Without the capture plugin (ostrobar-capture) Hyprland paints a left-out
// layer black; with it, the layer is left out. Set at start, on a change, and again after every
// Hyprland config reload (which drops rules set at runtime).
Singleton {
    id: root
    readonly property bool bar: Config.captureBar
    // (the notification streams under the bell can say otherwise: setBell)
    property var bellSays: null
    function setBell(seen) { bellSays = typeof seen === "boolean" ? seen : null }
    readonly property bool notifications: bellSays ?? Config.captureNotifications
    // the notifications in their own layer window: only when they and the bar differ
    readonly property bool splitPopups: bar !== notifications

    // more layers of the bar's, each seen by captures or not: a pill's windows of its own (the
    // notification streams placed on the screen: "ostrobar-popups-<stream>"). By whom → { namespace: seen }
    property var layers: ({})
    function setLayers(by, want) {
        const next = Object.assign({}, layers);
        next[by] = want ?? {};
        if (JSON.stringify(next) === JSON.stringify(layers)) return;
        layers = next;
        apply();
    }
    function rule(name, ns, hide) {
        return `hl.layer_rule({ name = "${name}", match = { namespace = "^${ns}$" }, no_screen_share = ${hide} })`;
    }
    // the rules as they are now: built when it runs (a binding would still hold the last state
    // while onBarChanged runs: each change set the one before). A change while the last one is
    // still being set: set again once it's done (a running Process doesn't start over)
    function apply() {
        if (set.running) { set.again = true; return }
        const more = [];
        for (const by of Object.keys(layers))
            for (const ns of Object.keys(layers[by] ?? {})) more.push(rule("ostrobar-capture-" + ns.replace(/^ostrobar-/, ""), ns, !layers[by][ns]));
        set.command = ["hyprctl", "eval", [rule("ostrobar-capture-bar", "ostrobar", !bar),
                                           rule("ostrobar-capture-popups", "ostrobar-popups", !notifications)].concat(more).join("\n")];
        set.running = true;
    }
    Process {
        id: set
        property bool again: false
        onExited: if (again) { again = false; root.apply() }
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
    // the count-in before a recording (seconds, 0: none; the capture pill shows it)
    readonly property int countIn: Config.captureCountIn
    function setCountIn(n) { Config.setMembers("captures", { countIn: n > 0 ? n : null }) }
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
