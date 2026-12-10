import QtQuick
import Quickshell.Hyprland
import qs.elements

// hyprland/window: the active window's title (up to 40 characters, 20 when compact), as a pill for any PillBox.
// Only while that window is on the workspace being shown: Hyprland keeps the last active window
// when you switch to an empty workspace. Gone when there's no title (or while `away`).
ButtonPill {
    accessibleName: Language.t("windowTitle.window_title")      // for screen readers
    readonly property var w: Hyprland.activeToplevel
    readonly property string title: w && (w.workspace === Hyprland.focusedWorkspace || w.workspace?.name.startsWith("special:")) ? (w.title ?? "") : ""
    readonly property int most: compact ? 20 : 40     // compact (a narrow bar): 20 characters
    text: title.length > most ? title.slice(0, most - 1) + "…" : title
    shown: !away && title !== ""
    padding: Theme.space(2)
    hoverColor: textColor
    clickable: false
}
