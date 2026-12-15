import QtQuick
import qs.elements

// one setting of a pill: on/off chips, or a field (a text, a number, a list as "a, b");
// an object (a stop …) is shown, set elsewhere (its card, its setup)
Column {
    id: ps
    property var host                       // SettingsPill
    readonly property string cardLayout: "list"
    property string pillType
    property string key
    property var fallback
    property var own                    // undefined: not set, the default is on
    property string note
    property var options: []            // [[value, what]] the comments list: chips instead of a field
    property var unusedWith: v => []    // the settings a value leaves without use (taken out with it)
    property var place: null            // places on the screen ("placeable"): { width, height, onBar }
    // its words from the pill's languages/ (Language.pillSetting); a pill not there yet: the key
    // and its Config.json comment, the listed values as they are
    // (label, labelNote: a setting the bar gives every pill, worded by the settings pill: opensAs)
    property string label: ""
    property string labelNote: ""
    readonly property string name: label || Language.pillSetting(pillType, key, "") || key
    readonly property string said: labelNote || Language.pillSetting(pillType, key, "note")
    readonly property bool worded: said !== ""
    function optionName(o) { return Language.pillSetting(pillType, key, "option." + Language.optionKey(o[0])) || o[2] || o[0] || Language.t("settings.empty") }
    function optionNote(o) { return Language.pillSetting(pillType, key, "option." + Language.optionKey(o[0]) + ".note") || (label ? o[1] : "") }
    readonly property bool isSet: own !== undefined
    readonly property var value: isSet ? own : fallback
    // (a list of objects, as the notification streams: shown by their names, set in config.json)
    readonly property bool records: fallback && typeof fallback === "object" && typeof fallback.length === "number"
                                    && Array.from(fallback).concat(Array.from(value ?? [])).some(x => x && typeof x === "object")
    readonly property string kind: typeof fallback === "boolean" ? "bool" : typeof fallback === "number" ? "number"
                                 : records ? "object"
                                 : fallback && typeof fallback === "object" && typeof fallback.length === "number" ? "list" : fallback !== null && typeof fallback === "object" ? "object" : "text"
    // (a list arrives as a QML sequence, not an Array: Array.from)
    function shown(v) { return kind === "list" ? Array.from(v ?? []).join(", ") : records ? Array.from(v ?? []).map(x => x?.name ?? "…").join(", ") : kind === "object" ? (v?.name ?? JSON.stringify(v)) : String(v ?? "") }
    function write(v) {
        const same = JSON.stringify(v) === JSON.stringify(kind === "list" ? Array.from(fallback) : fallback);
        if (same && !isSet) return;
        const changes = { [key]: same ? null : v };
        for (const k of unusedWith(v)) changes[k] = null;
        Config.setPill(pillType, changes);
    }
    function fromText(t) {
        t = t.trim();
        if (kind === "number") { const n = Number(t); return t === "" || isNaN(n) ? undefined : n }
        if (kind === "list") {
            const items = t ? t.split(",").map(x => x.trim()).filter(x => x) : [];
            if (!Array.from(fallback).some(x => typeof x === "number")) return items;
            // numbers: one that isn't (a typo) keeps what was set, as a number field does (it saved null)
            const nums = items.map(Number);
            return nums.some(isNaN) ? undefined : nums;
        }
        return t;
    }
    Item {
        width: ps.width; height: Theme.px(30)
        Text {
            x: Theme.px(8); width: Theme.px(150); anchors.verticalCenter: parent.verticalCenter
            elide: Text.ElideRight
            text: ps.name
            color: ps.isSet ? Theme.text : Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        DropDown {      // one of the listed values (a label of its own: opensAs' "its own")
            x: Theme.px(164); anchors.verticalCenter: parent.verticalCenter
            visible: ps.kind === "text" && ps.options.length > 0
            host: ps.host; label: ps.name; navId: "pill-" + ps.pillType + "-" + ps.key
            options: ps.options.map(o => [o[0], ps.optionName(o)])
            value: ps.value
            onChosen: v => ps.write(v)
        }
        OnOff {
            x: Theme.px(164); anchors.verticalCenter: parent.verticalCenter
            visible: ps.kind === "bool"
            name: ps.name
            on: ps.value === true
            onTurned: v => ps.write(v)
        }
        Rectangle {
            visible: ps.kind !== "bool" && !(ps.kind === "text" && ps.options.length > 0)
            x: Theme.px(164); width: parent.width - x - Theme.px(28); height: Theme.px(24); radius: Theme.px(6)
            anchors.verticalCenter: parent.verticalCenter
            color: ps.kind === "object" ? "transparent" : Theme.bgRaised
            border.width: Theme.px(1); border.color: field.activeFocus ? Theme.accent : "transparent"
            TextInput {
                id: field
                Accessible.name: ps.name
                Accessible.ignored: !visible
                anchors.fill: parent; anchors.leftMargin: Theme.space(2); anchors.rightMargin: Theme.space(2)
                verticalAlignment: TextInput.AlignVCenter
                clip: true
                readOnly: ps.kind === "object"
                activeFocusOnTab: !readOnly
                selectByMouse: true
                color: ps.kind === "object" ? Theme.textSoft : Theme.text; selectionColor: Theme.bgSelect
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                text: ps.isSet ? ps.shown(ps.own) : ""
                Text {      // not set: the default, faint (set to nothing: "(empty)")
                    anchors.verticalCenter: parent.verticalCenter
                    visible: !field.text && !field.activeFocus
                    text: ps.isSet ? Language.t("settings.empty") : ps.shown(ps.fallback) || Language.t("settings.empty")
                    color: Theme.textFaint
                    font: field.font
                }
                // what's set, followed (a plain `text = …` would stop it: the field stays when its value changes)
                function show() { text = Qt.binding(() => ps.isSet ? ps.shown(ps.own) : "") }
                function apply() {
                    if (readOnly) return;
                    const v = ps.fromText(text);
                    if (v !== undefined) {
                        if (text.trim() === "" && ps.kind !== "text") ps.write(ps.fallback);
                        else if (text.trim() !== "" || ps.isSet) ps.write(v);
                    }
                    show();
                }
                Keys.onReturnPressed: e => { apply(); ps.host.takeFocus(); e.accepted = true }
                Keys.onEnterPressed: e => { apply(); ps.host.takeFocus(); e.accepted = true }
                Keys.onEscapePressed: e => { show(); ps.host.focusCard(); e.accepted = true }
                onActiveFocusChanged: if (!activeFocus) apply()
            }
        }
        Text {   // back to the default
            anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
            anchors.verticalCenter: parent.verticalCenter
            visible: ps.isSet && ps.kind !== "object"
            text: "↺"
            color: rs.containsMouse ? Theme.accent : Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("medium")
            MouseArea { id: rs; anchors.fill: parent; anchors.margins: -Theme.space(1); hoverEnabled: true
        readonly property bool a11ySpeaks: true; Accessible.role: Accessible.Button; Accessible.name: Language.t("settings.reset"); Accessible.ignored: !visible
                        cursorShape: Qt.PointingHandCursor; onClicked: Config.setPill(ps.pillType, { [ps.key]: null }) }
        }
    }
    Text {
        visible: ps.note !== "" || ps.worded || ps.kind === "object" || ps.options.length > 0
        x: Theme.px(164); width: ps.width - x - Theme.px(28)
        wrapMode: Text.WordWrap
        // worded: what it does (its values have names of their own), and its key in config.json;
        // else the listed values with what each is, then the rest of the comment
        text: (ps.worded ? [ps.said].concat(ps.options.filter(o => ps.optionNote(o)).map(o => `${ps.optionName(o)}: ${ps.optionNote(o)}`), [Language.t("settings.in_config_json", { key: ps.key })])
                         : ps.options.map(o => `${ps.optionName(o)}: ${o[1]}`).concat(ps.note ? [ps.note] : []))
              .concat(ps.records ? [ps.place ? Language.t("settings.place_them_on_the_screen_below") : Language.t("settings.set_in_config_json_the_pill")] : ps.kind === "object" ? [Language.t("settings.set_in_its_card_or_its")] : []).join("\n")
        color: Theme.textFaint
        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
        bottomPadding: Theme.space(1)
    }
    ActionButton {   // a place on the screen for each: dragged or moved with the keys
        visible: ps.place !== null
        x: Theme.px(164)
        label: Theme.icon("monitor") + "  " + Language.t("settings.place_on_the_screen")
        onClicked: ps.host.placeOnScreen(ps.pillType, ps.key, ps.place, JSON.parse(JSON.stringify(Array.from(ps.value ?? []))))
    }
}
