pragma Singleton
import QtQuick
import Quickshell
import "compositor"

// What the bar asks of the compositor (the window manager), in one place: the bar says what it
// needs here, and an adapter for the running compositor does it (elements/compositor/). Another
// compositor (niri, Sway…) is one more adapter file and one LazyLoader below; without an adapter
// the bar still runs, only without these touches.
//
// What the bar needs (an adapter does what its compositor has a way for; see compositor/README.md):
//   stillLayers   the bar's own windows (layer namespaces) that change size while you use them: the
//                 bar's window grows when the pointer reaches a pill that opens a card and shrinks
//                 again after (Bar.qml roomWanted). The compositor shouldn't animate that: Hyprland
//                 stretches and slides the bar's picture on every resize (a blink on each hover).
//                 Every namespace in Bar.qml is listed here (tests/compositor_test.py).
Singleton {
    id: root

    // which compositor runs the session, from what it puts in the environment: "hyprland", "niri",
    // "sway", or "" (unknown)
    readonly property string name: Quickshell.env("HYPRLAND_INSTANCE_SIGNATURE") ? "hyprland"
                                 : Quickshell.env("NIRI_SOCKET") ? "niri"
                                 : Quickshell.env("SWAYSOCK") ? "sway"
                                 : ""

    // (a pattern: the notification streams' windows, "ostrobar-popups-<stream>")
    readonly property var stillLayers: ["ostrobar", "ostrobar-popups", "ostrobar-popups-[a-z0-9-]+"]

    // the compositor read its config again (Hyprland: hyprland.lua changed, or `hyprctl reload`)
    signal reloaded()

    // the running compositor's adapter, given the needs above
    LazyLoader { active: root.name === "hyprland"; HyprlandAdapter { stillLayers: root.stillLayers; compositor: root } }
}
