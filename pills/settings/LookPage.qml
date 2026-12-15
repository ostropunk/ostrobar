import QtQuick
import qs.elements

// Look: the sizes (a slider and an exact number each) and the fonts
CardList {
    property var pill              // SettingsPill
    spacing: 0
    width: parent ? parent.width : 0
    Label { visible: !pill.fullShown; leftPadding: Theme.space(2); height: visible ? Theme.px(22) : 0; text: Language.t("settings.look") }   // All settings has it as its title
    // a size: its slider, the exact number, back to the theme's (one row of pill.lookRows)
    Component {
        id: lookRow
        Item {
            id: lrow
            required property var modelData
            readonly property string key: modelData.key
            readonly property int from: Theme.lookRanges[key][0]
            readonly property int to: Theme.lookRanges[key][1]
            // the field's text as a number, if it is one (NaN otherwise)
            readonly property real typed: /^\s*-?\d+\s*$/.test(field.text) ? parseInt(field.text) : NaN
            readonly property bool typedOk: !isNaN(typed) && typed >= from && typed <= to
            // Enter / leaving the field: keep what's typed, held to the range; nothing
            // usable typed → back to the value that's on
            function apply() {
                if (isNaN(typed)) { field.text = current; return }
                const v = Math.max(from, Math.min(to, typed));
                pill.preview(key, v);
                pill.commit();
                field.text = v;
            }
            readonly property int current: Theme.size(key, modelData.def)
            readonly property bool own: typeof Config.look[key] === "number"   // set in config.json
            width: parent.width; height: pill.rowHeight
            onCurrentChanged: if (!field.activeFocus) field.text = current
            readonly property real labelWant: lname.implicitWidth + Theme.px(4)

            Text {
                id: lname
                x: Theme.px(8); width: pill.formLabelWidth; anchors.verticalCenter: parent.verticalCenter
                elide: Text.ElideRight
                text: Language.t(lrow.modelData.label)
                color: lrow.own ? Theme.text : Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            Slider {
                x: Theme.px(12) + pill.formLabelWidth; width: parent.width - x - Theme.px(98)
                anchors.verticalCenter: parent.verticalCenter
                from: lrow.from; to: lrow.to; stepSize: lrow.modelData.step
                value: lrow.current
                // for screen readers: what it sets and its value in words ("Size, 100 percent")
                accessibleName: Language.t(lrow.modelData.label)
                accessibleValue: Language.t(({ "%": "settings.unit.percent", ms: "settings.unit.milliseconds", px: "settings.unit.pixels" })[lrow.modelData.unit],
                                     { value: Math.round(value) })
                onPressedChanged: if (pressed) pill.pinForInput()
                onMoved: v => pill.preview(lrow.key, v)
                onReleased: pill.commit()
            }
            Rectangle {   // the exact number: type it, Enter (or leaving the field) keeps it
                id: fieldBox
                x: parent.width - Theme.px(92); width: Theme.px(44); height: Theme.px(22); radius: Theme.px(6)
                anchors.verticalCenter: parent.verticalCenter
                color: Theme.bgRaised
                // red while what's typed is outside the range (Enter then uses the nearest end)
                border.width: Theme.px(1)
                border.color: field.activeFocus && field.text !== "" && !lrow.typedOk ? Theme.error
                            : field.activeFocus ? Theme.accent : "transparent"
                TextInput {
                    id: field
                    Accessible.name: Language.t(lrow.modelData.label)
                    Accessible.ignored: !visible
                    anchors.fill: parent; anchors.leftMargin: Theme.space(1); anchors.rightMargin: Theme.space(1.5)
                    verticalAlignment: TextInput.AlignVCenter
                    horizontalAlignment: TextInput.AlignRight
                    maximumLength: 6
                    selectByMouse: true
                    activeFocusOnTab: true
                    color: Theme.text; selectionColor: Theme.bgSelect
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    Component.onCompleted: text = lrow.current
                    onTextEdited: if (lrow.typedOk) pill.preview(lrow.key, lrow.typed)
                    Keys.onReturnPressed: e => { lrow.apply(); e.accepted = true }
                    Keys.onEnterPressed: e => { lrow.apply(); e.accepted = true }
                    onActiveFocusChanged: if (!activeFocus && text !== String(lrow.current)) lrow.apply()
                    Keys.onEscapePressed: e => { pill.dropPreview(lrow.key); text = lrow.current; pill.focusCard(); e.accepted = true }
                }
                MouseArea {   // a click into it pins the card and takes the keyboard, then lets the field have it
                    anchors.fill: parent
                    cursorShape: Qt.IBeamCursor
                    onPressed: m => {
                        pill.pinForInput();
                        if (!field.activeFocus) { field.forceActiveFocus(); field.selectAll() }
                        m.accepted = false;
                    }
                }
            }
            Text {
                x: fieldBox.x + fieldBox.width + Theme.px(4); anchors.verticalCenter: parent.verticalCenter
                text: lrow.modelData.unit
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
            }
            Text {   // back to the theme's value
                anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
                anchors.verticalCenter: parent.verticalCenter
                visible: lrow.own
                text: "↺"
                color: rm.containsMouse ? Theme.accent : Theme.textDim
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                MouseArea { id: rm; anchors.fill: parent; anchors.margins: -Theme.space(1); hoverEnabled: true
    readonly property bool a11ySpeaks: true; Accessible.role: Accessible.Button; Accessible.name: Language.t("settings.reset"); Accessible.ignored: !visible
                            cursorShape: Qt.PointingHandCursor; onClicked: pill.resetSize(lrow.key) }
            }
        }
    }
    Repeater { model: pill.lookRows.filter(r => !r.motion); delegate: lookRow }

    // motion, its own part: on or reduced, and how long a movement takes (only while it moves)
    Item { width: Theme.px(1); height: Theme.px(14) }
    Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.motion") }
    FormRow {   // config.json "reduceMotion": no animation, nothing that moves by itself
        label: Language.t("settings.motion_mode")
        DropDown {
            host: pill; label: Language.t("settings.motion_mode"); navId: "look-motion"
            options: [[false, Language.cap(Language.t("settings.animated"))], [true, Language.cap(Language.t("settings.reduced_nothing_moves"))]]
            value: Theme.reduceMotion
            onChosen: v => Config.setValue("reduceMotion", v ? true : null)
        }
    }
    Repeater { model: Theme.reduceMotion ? [] : pill.lookRows.filter(r => r.motion); delegate: lookRow }
}
