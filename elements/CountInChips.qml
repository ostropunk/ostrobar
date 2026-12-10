import QtQuick
import qs.elements

// The count-in before a screen recording (config "captures": "countIn", seconds; Captures.qml): none,
// 3, 5 or 10 s, as chips. The capture card and All settings → Captures show it.
CardRow {
    id: root
    property int chipHeight: Theme.px(22)
    Repeater {
        // the usual ones, and one set in config.json that isn't among them
        model: [0, 3, 5, 10].concat([0, 3, 5, 10].includes(Captures.countIn) ? [] : [Captures.countIn])
        Chip {
            required property int modelData
            height: root.chipHeight
            text: modelData ? Language.t("bar.s", { model_data: modelData }) : Language.t("bar.no_count_in")
            accessibleName: modelData ? Language.t("bar.s_count_in", { model_data: modelData }) : ""
            selected: Captures.countIn === modelData
            accent: Theme.accent
            onClicked: Captures.setCountIn(modelData)
        }
    }
}
