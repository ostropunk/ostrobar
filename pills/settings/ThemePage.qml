import QtQuick
import qs.elements

// Theme: a row per scheme, a chip per variant; the automations switch
CardList {      // the themes, then the automations row
    property var pill              // SettingsPill
    width: parent ? parent.width : 0
    spacing: 0
    CardList {
        width: parent.width
        spacing: 0
        announcePosition: true      // "Everforest, 3 of 8"
        Repeater {
            model: Catalog.schemes
            // a row per scheme (a folder in themes/), with a chip per variant (a file in it)
            delegate: Rectangle {
                id: trow
                required property string modelData      // the scheme's folder
                readonly property string fileName: modelData
                // its variants, in the order their files give ("order")
                readonly property var variants: Catalog.variantsOf(fileName).map(v => v.variant)
                function specOf(variant) { return Catalog.specs[`${fileName}/${variant}`] ?? {} }
                readonly property bool current: Theme.name.startsWith(fileName + "/")
                // the variant a click on the row picks: light or dark like the theme on now, else the first
                readonly property string preferred: variants.find(v => (specOf(v).light === true) === Theme.light) ?? variants[0] ?? ""
                property string hovered: ""             // a variant chip under the mouse: the swatch shows it
                readonly property string shown: hovered || (current ? Theme.name.slice(fileName.length + 1) : preferred)
                readonly property var spec: specOf(shown)
                // a colour of the variant shown (not the theme on now): a palette name or a colour
                function hue(key) { const v = spec.colors?.[key]; return v === undefined ? "transparent" : (spec.palette?.[v] ?? v) }
                function choose(variant) { if (variant && Theme.name !== `${fileName}/${variant}`) Config.setValue("theme", `${fileName}/${variant}`) }

                width: parent.width; height: pill.rowHeight
                radius: Theme.px(8)
                color: tm.containsMouse || hovered ? Theme.bgRaised : "transparent"
                // the keyboard: a row of the theme (its mouse area), then its variant chips
                readonly property string cardLayout: "row"

                // for screen readers: the theme, on or not (its variants are chips of their own)
                readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.Button
                Accessible.name: trow.specOf(trow.variants[0]).name ?? trow.fileName
                Accessible.checkable: true
                Accessible.checked: trow.current
                Accessible.ignored: !visible
                MouseArea {     // under the chips: the row picks a variant itself (preferred)
                    id: tm
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: if (!trow.current) trow.choose(trow.preferred)
                }
                // its colours: its background with its hues on it
                Rectangle {
                    id: swatch
                    x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                    width: Theme.px(58); height: Theme.px(18); radius: Theme.px(9)
                    color: trow.hue("bg")
                    border.width: Theme.px(1); border.color: trow.hue("border")
                    Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
                    Row {
                        anchors.centerIn: parent
                        spacing: Theme.space(0.5)
                        Repeater {
                            model: ["red", "yellow", "green", "aqua", "blue", "purple"]
                            delegate: Rectangle {
                                required property string modelData
                                width: Theme.px(7); height: Theme.px(7); radius: Theme.px(4)
                                color: trow.hue(modelData)
                            }
                        }
                    }
                }
                Text {
                    x: swatch.x + swatch.width + Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                    text: trow.specOf(trow.variants[0]).name ?? trow.fileName
                    color: trow.current ? Theme.accent : Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: trow.current
                }
                Text {      // a scheme with one variant: no chips, a tick when it's on
                    anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                    anchors.verticalCenter: parent.verticalCenter
                    visible: trow.current && trow.variants.length < 2
                    text: "✓"
                    color: Theme.accent
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                CardRow {
                    anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Theme.space(0.5)
                    visible: trow.variants.length > 1
                    Repeater {
                        model: trow.variants
                        delegate: Chip {
                            required property string modelData
                            text: trow.specOf(modelData).variant ?? modelData
                            selected: Theme.name === `${trow.fileName}/${modelData}`
                            accent: Theme.accent
                            implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                            onClicked: trow.choose(modelData)
                            HoverHandler {
                                onHoveredChanged: if (hovered) trow.hovered = parent.modelData
                                                  else if (trow.hovered === parent.modelData) trow.hovered = ""
                            }
                        }
                    }
                }
            }
        }
    }

    CardRow {   // only with automations in config.json ("automations"): follow them or not ("automationsOn")
        id: automationsRow
        visible: Automations.available
        topPadding: Theme.space(1)
        leftPadding: Theme.space(1.5)
        spacing: Theme.space(2)
        Chip {
            id: automationsChip
            text: Language.t("settings.follow_the_automations")
            selected: Automations.on
            accent: Theme.accent
            onClicked: Automations.setOn(!selected)
        }
        Label {    // what they say now: wraps under itself when it's long (theme · dnd · night light)
            anchors.verticalCenter: parent.verticalCenter
            anchors.verticalCenterOffset: parent.topPadding / 2
            width: automationsRow.parent.width - automationsRow.leftPadding - automationsChip.width - automationsRow.spacing - Theme.px(6)
            wrapMode: Text.WordWrap
            text: Automations.on ? (Automations.status || Language.t("settings.no_automation_now")) : Language.t("settings.off_nothing_changes_by_itself")
        }
    }
}
