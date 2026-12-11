import QtQuick
import qs.elements

// One setting a row (docs/explanation/decisions.md, "A settings form shows only what applies"): its
// name on the left, where Utseende's sliders have theirs, then what sets it: a DropDown for one choice
// of several, chips for several at once, an OnOff for a setting you can leave out.
//     FormRow { label: Language.t("settings.bar_position"); DropDown { … } }
Item {
    id: fr
    property string label
    property real labelWidth: Theme.px(126)
    default property alias content: box.data
    width: parent ? parent.width : 0
    height: Math.max(name.height, box.height) + Theme.space(1.5)
    Text {
        id: name
        x: Theme.px(8); width: fr.labelWidth
        height: Math.max(Theme.control, implicitHeight)
        verticalAlignment: Text.AlignVCenter
        wrapMode: Text.WordWrap
        text: fr.label
        color: Theme.textSoft
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
    CardFlow {
        id: box
        x: name.x + fr.labelWidth + Theme.px(4)
        width: fr.width - x - Theme.px(8)
        spacing: Theme.space(1.5)
    }
}
