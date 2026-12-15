import QtQuick
import qs.elements

// Accessibility: which aids are set up (the installer's), and a terminal to choose and set them up
CardList {
    property var pill              // SettingsPill
    spacing: 0
    id: acp
    width: parent ? parent.width : 0
    Component.onCompleted: pill.readAccess()
    Note { text: Language.t("settings.what_the_installer_sets_up_for") }
    Note { text: Language.t("settings.a_screen_reader_reads_that_terminal") }
    Gap {}
    Repeater {
        model: pill.accessNeeds
        delegate: Item {
            id: arow
            required property var modelData
            readonly property bool on: pill.accessOn.includes(modelData.key)
            width: acp.width; height: Math.max(Theme.px(30), label.implicitHeight + Theme.px(10))
            readonly property bool navStop: true
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.ListItem
            Accessible.name: Language.t(modelData.label) + ", " + (on ? Language.t("settings.set_up_2") : Language.t("settings.not_set_up"))
            Accessible.ignored: !visible
            Text {
                id: label
                x: Theme.px(8); width: parent.width - Theme.px(150); anchors.verticalCenter: parent.verticalCenter
                wrapMode: Text.WordWrap
                text: Language.t(arow.modelData.label)
                color: arow.on ? Theme.text : Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            Text {   // a sign and a word, not colour alone
                anchors.right: parent.right; anchors.rightMargin: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                text: arow.on ? "✓ " + Language.t("settings.set_up_2") : "– " + Language.t("settings.not_set_up")
                color: arow.on ? Theme.accent : Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
        }
    }
    Gap {}
    Item {
        width: acp.width; height: Theme.px(28)
        Chip { toggles: false
            x: Theme.px(8)
            text: Language.t("settings.choose_and_set_up")
            onClicked: { pill.close(); Installs.setUpAccess() }     // the terminal gets the keyboard
        }
    }
    Gap {}
    Note { text: Language.t("settings.taking_one_out_again_install_sh") }
}
