import QtQuick
import Quickshell
import Quickshell.Hyprland
import qs.elements

// The music client's workspace: a button pill for any PillBox. Click = show the special
// workspace `workspace` (closing whatever the box has open), or, while nothing's on it, start
// `command` straight onto it; highlighted while that workspace is shown here.
ButtonPill {
    accessibleName: Language.t("musicClient.music_player")      // for screen readers
    // ── settings: defaults in MusicClientConfig.json, your own in config.json ──
    property string workspace: "music"
    property string command: "kitty --title rmpc rmpc"
    readonly property string special: "special:" + workspace

    fixedWidth: Theme.px(32)
    active: SpecialWorkspaces.activeSpecial[box?.window?.screen?.name ?? ""] === special
    icon: Theme.icon("musicClient")
    // its own look, the music pill's yellow: themes/default.json in this folder
    PillTheme { id: look; name: "musicClient" }
    iconColor: look.color("icon")
    onClicked: {
        box?.closeAll();
        // a special workspace is there only while something's on it
        if (Hyprland.workspaces.values.some(w => w.name === special))
            Hyprland.dispatch(`hl.dsp.workspace.toggle_special(${JSON.stringify(workspace)})`);
        else
            Hyprland.dispatch(`hl.dsp.exec_cmd(${JSON.stringify(command)}, { workspace = ${JSON.stringify(special)} })`);
    }
}
