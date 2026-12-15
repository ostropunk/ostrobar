import QtQuick
import qs.elements

// a row of chips for one entry of a top-level object in config.json ("dateTime": { "clock" }):
// [value, label] each. `language`: the value the language and place give when it's not set
// (marked *, and on while nothing is set); choosing it, or the default's value, takes the
// entry out of your file again, so it follows the language
// one of several for a member of a config group ("dateTime": "clock"), as a drop-down in a FormRow;
// the language's own choice marked "*" and kept out of the config. `ownKey`: a choice that writes
// nothing itself but shows a field for a value of your own (the row under it, while `ownShown`)
DropDown {
    id: ch          // (host: SettingsPill, as any DropDown's)
    property string group
    property string key
    property var choices: []
    property var language: undefined
    property var sameAs: ({})          // a value without a choice of its own → the choice that looks the same
    property string ownKey: ""
    property bool ownPicked: false
    readonly property var current: { const g = Config.data[group]; return g && typeof g === "object" ? g[key] ?? "" : "" }
    readonly property bool ownShown: ownKey !== "" && (ownPicked || current !== "" && sameAs[current] === undefined && !choices.some(c => c[0] === current))
    function choose(v) {
        if (ownKey && v === ownKey) { ownPicked = true; return }
        ownPicked = false;
        const d = Config.defaults[group]?.[key];
        Config.setMembers(group, { [key]: v === d || v === language ? null : v });
    }
    navId: group + "-" + key
    options: choices.map(c => [c[0], c[1] + (c[0] === language ? " *" : "")])
    value: ownShown ? ownKey : current === "" && language !== undefined ? language : (sameAs[current] ?? current)
    onChosen: v => choose(v)
}
