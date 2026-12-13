import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// Hyprland's side of Compositor.qml: layer rules set at runtime (`hyprctl eval`: a Hyprland
// with the Lua config), each by name so setting it again replaces it. Set at start and again
// after every Hyprland config reload, which drops rules set at runtime.
//   stillLayers → no_anim: Hyprland animates a layer's size changes ("layers" in the config's
//   animations, on by default); with no_anim the bar's window just takes its new size.
Scope {
    id: root
    required property var stillLayers      // Compositor.qml
    property var compositor                // Compositor.qml (its reloaded())

    function rules() {
        return stillLayers.map(ns =>
            `hl.layer_rule({ name = "ostrobar-still-${ns}", match = { namespace = "^${ns}$" }, no_anim = true })`).join("\n");
    }
    function apply() {
        if (set.running) { set.again = true; return }
        set.command = ["hyprctl", "eval", rules()];
        set.running = true;
    }
    Process {
        id: set
        property bool again: false
        // "ok", or why not (an older Hyprland without Lua): the bar works on, its window animated
        stdout: StdioCollector {
            onStreamFinished: if (text.trim() !== "ok")
                console.warn(`Compositor (Hyprland): the bar's layer rules weren't set (${text.trim() || "no answer"}); the bar may blink when a card opens`)
        }
        onExited: if (again) { again = false; root.apply() }
    }
    Connections {
        target: Hyprland
        function onRawEvent(ev) { if (ev.name === "configreloaded") { root.apply(); root.compositor?.reloaded() } }
    }
    Component.onCompleted: apply()
}
