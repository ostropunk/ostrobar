import QtQuick
import qs.elements

// Apps in the theme: the installed apps that can take the bar's colours, each on or off
CardList {
    property var pill              // SettingsPill
    spacing: 0
    id: ap
    width: parent ? parent.width : 0
    Component.onCompleted: pill.readApps()
    Note { text: Language.t("settings.they_take_the_bar_s_colours") }
    Gap {}
    Repeater {
        model: pill.appList
        delegate: Column {
            id: arow
            required property var modelData
            readonly property bool asking: pill.askApp === modelData.app
            width: ap.width
            Item {
                width: ap.width; height: Theme.px(32)
                Text {
                    x: Theme.px(8); width: Theme.px(260); anchors.verticalCenter: parent.verticalCenter
                    elide: Text.ElideRight
                    text: pill.appTitle(arow.modelData)
                    color: arow.modelData.on ? Theme.text : Theme.textSoft
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                OnOff {
                    x: Theme.px(280); anchors.verticalCenter: parent.verticalCenter
                    name: pill.appTitle(arow.modelData)
                    on: arow.modelData.on || arow.asking
                    onTurned: v => pill.setApp(arow.modelData, v)
                }
            }
            // not set up yet: what the installer will do, and Set up / Cancel (nothing runs before)
            CardList {
                visible: arow.asking
                width: ap.width
                spacing: Theme.space(1); bottomPadding: Theme.space(2)
                Note {
                    text: arow.modelData.app === "sddm" ? Language.t("settings.login_screen_needs_sudo")
                        : Language.t("settings.app_needs_a_line", { app: pill.appTitle(arow.modelData), file: arow.modelData.file || "?" })
                }
                CardRow {
                    x: Theme.px(8); spacing: Theme.space(1.5)
                    Chip { toggles: false; text: Language.t("settings.set_up"); accent: Theme.accent; onClicked: pill.setApp(arow.modelData, "setup") }
                    Chip { toggles: false; text: Language.t("settings.cancel"); onClicked: pill.askApp = "" }
                }
            }
        }
    }
    Gap {}
    Note { text: Language.t("settings.which_file_each_one_gets_docs") }
}
