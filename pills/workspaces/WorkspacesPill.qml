import QtQuick
import Quickshell.Hyprland
import qs.elements

// hyprland/workspaces as button pills, one per workspace — put it in any PillBox:
//   PillBox { WorkspacesPill {} }
// All outputs, named and special workspaces shown, waybar's icons. Scroll steps through the
// normal workspaces (no wraparound). special:music and special:signal have pills of their own
// (MusicClientPill, SignalPill), so they're left out here.
Repeater {
    id: root
    property var hidden: ["special:music", "special:signal"]

    // Hyprland 0.56+ (Lua config): dispatch takes a Lua dispatcher expression.
    // Hyprland 0.57 gives named workspaces ("steam", "game", "krita") no numeric id, so
    // Quickshell reports -1 for them as well as for the special ones: tell them apart by name.
    function isSpecial(ws) { return ws.name.startsWith("special:") }
    function focusWorkspace(ws) {
        if (isSpecial(ws)) Hyprland.dispatch(`hl.dsp.workspace.toggle_special(${JSON.stringify(ws.name.replace(/^special:/, ""))})`);
        else if (ws.id > 0) Hyprland.dispatch(`hl.dsp.focus({ workspace = ${JSON.stringify(String(ws.id))} })`);
        else Hyprland.dispatch(`hl.dsp.focus({ workspace = ${JSON.stringify("name:" + ws.name)} })`);
    }
    // numbered first, then named ones, then special ones; one entry per name
    function rank(w) { return isSpecial(w) ? 2e6 : w.id > 0 ? w.id : 1e6 }
    readonly property var sorted: {
        const seen = new Set();
        return [...Hyprland.workspaces.values]
            .filter(w => !hidden.includes(w.name) && !seen.has(w.name) && seen.add(w.name))
            .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
    }
    function step(dir) {
        const list = sorted.filter(w => !isSpecial(w));
        const i = list.findIndex(w => w.name === Hyprland.focusedWorkspace?.name);
        const next = list[Math.max(0, Math.min(list.length - 1, i - dir))];
        if (next && next.name !== Hyprland.focusedWorkspace?.name) focusWorkspace(next);
    }

    model: sorted
    delegate: ButtonPill {
        objectName: "workspaces"
        required property var modelData
        readonly property string shortName: modelData.name.replace(/^special:/, "")
        // ⚠ something happened there (urgent window), ◉ shown on a monitor,
        // app icon for named workspaces, ◯ otherwise
        readonly property string glyph: modelData.urgent ? Theme.icon("warning")
                                      : modelData.active ? Theme.icon("workspaceShown")
                                      : Theme.icon("workspace." + shortName, Theme.icon("workspace"))   // a named one's own
        text: glyph + " " + shortName
        accessibleName: L.t("Workspace %1", shortName) + (modelData.urgent ? ", " + L.t("needs attention") : modelData.active ? ", " + L.t("shown") : "")
        textColor: Theme.buttonText
        hoverColor: Theme.buttonHover
        padding: Theme.space(1)
        active: modelData.focused
        urgent: modelData.urgent
        wheelEnabled: true
        onScrolled: dir => root.step(dir)
        onClicked: root.focusWorkspace(modelData)
    }
}
