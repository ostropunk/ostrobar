import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// Keyboard shortcuts: your keys file (keys.json, elements/KeyMap.qml), each action with its keys: a key
// taken off with Enter on it, one added by pressing it (KeyMap.listen); then Hyprland's other binds
// (elements/scripts/keybinds.py: its list, with what hyprland.lua says each does; read again after each
// Hyprland reload, so an edit shows), as they are
CardList {
    id: kp
    property var pill              // SettingsPill
    spacing: 0
    width: parent ? parent.width : 0
    property var binds: []
    Process {
        id: readBinds
        running: true
        command: ["python3", Quickshell.shellPath("elements/scripts/keybinds.py")]
        stdout: StdioCollector { onStreamFinished: { try { kp.binds = JSON.parse(text) } catch (e) { kp.binds = [] } } }
    }
    // an edit to hyprland.lua, or the bar's binds written again: Hyprland reloads, and so does this list
    Connections { target: Compositor; function onReloaded() { readBinds.running = true } }
    // keys.json's parts: the Hyprland binds, the bar's navigation, then each card's
    readonly property var parts: { KeyMap.data; const ps = Object.keys(KeyMap.data);
        return ["hyprland", "bar"].filter(p => ps.includes(p)).concat(ps.filter(p => p !== "hyprland" && p !== "bar")) }
    Note { text: Language.t("settings.keys_intro") }
    Repeater {
        model: kp.parts
        Column {
            id: kpart
            required property string modelData
            width: kp.width
            Gap {}
            Label {
                leftPadding: Theme.space(2); height: Theme.px(22)
                text: kpart.modelData === "hyprland" ? Language.t("settings.anywhere_on_the_desktop")
                    : kpart.modelData === "bar" ? Language.t("settings.in_the_bar_while_the_keyboard")
                    : Language.t("settings.a_card_s_keys", { pill: Language.pillName(kpart.modelData) })
            }
            Repeater {
                model: { KeyMap.data; return Object.keys(KeyMap.data[kpart.modelData] ?? {}) }
                KeyEdit { required property string modelData; settings: pill; keyPart: kpart.modelData; keyAction: modelData }
            }
        }
    }
    Gap {}
    Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.hyprland_s_other_keys") }
    Repeater {      // (not the bar's own file's: they're above)
        model: kp.binds.filter(b => !b.action)
        KeyRow { required property var modelData; keys: modelData.keys.join("+"); text: bindLabel(modelData); note: modelData.description }
    }
    // the bar's own calls, said in words (else what the bind runs, as it is)
    function bindLabel(b) {
        const d = String(b.does ?? "");
        const known = {
            "bar nav": Language.t("settings.the_keyboard_to_the_bar"),
            "launcher toggle": Language.t("settings.open_the_launcher"),
            "music toggle": Language.t("settings.the_music_card"),
            "music next": Language.t("settings.next_track"),
            "music previous": Language.t("settings.previous_track"),
            "music playPause": Language.t("settings.play_pause"),
            "shot area": Language.t("settings.screenshot") + ": " + Language.t("settings.area"),
            "shot window": Language.t("settings.screenshot") + ": " + Language.t("settings.window"),
            "shot screen": Language.t("settings.screenshot") + ": " + Language.t("settings.screen"),
            "record": Language.t("settings.start_or_stop_a_recording"),
            "notifs toggle": Language.t("settings.notifications"),
            "settings toggle": Language.t("settings.all_settings")
        };
        if (b.bar && known[d]) return known[d];
        // a run of digit keys (keybinds.py digit_runs: Super+1…0), as one line: the workspaces they reach
        if (b.digits?.length) {
            const range = b.digits[0] + "–" + b.digits[b.digits.length - 1];
            if (d === "focus") return Language.t("settings.to_workspace", { range: range });
            if (d === "move") return Language.t("settings.move_the_window_to_workspace", { range: range });
            return d + " " + range;
        }
        const mode = /^mode toggle (\S+)/.exec(d);
        if (b.bar && mode) return Language.t("settings.mode", { mode: mode[1] });
        return d;
    }
}
