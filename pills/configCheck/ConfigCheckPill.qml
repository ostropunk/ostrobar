import QtQuick
import qs.elements

// ConfigCheckPill: what's wrong with the config (Config.problems), as a ⚠ and a count. Hover: each
// problem with its file and line, which config the bar runs on, and a button that opens yours in an
// editor. Hidden while nothing's wrong. Made by the bar (Config.layoutFor), see ConfigCheckConfig.json.
CardPill {
    id: root
    accessibleName: Language.t("configCheck.config_problems")      // for screen readers

    shown: Config.problems.length > 0

    function textOf(p) { return Config.problemText(p) }
    function whereOf(p) {
        const home = Config.home + "/";
        const file = p.file.startsWith(home) ? "~/" + p.file.slice(home.length) : p.file;
        return p.line ? Language.t("configCheck.line", { file: file, line: p.line }) : file;
    }

    tabInset: Theme.px(10)
    tab: TabRow {
        spacing: Theme.space(1.5)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: Theme.icon("warning")
            color: Theme.warning
            icon: true
        }
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            visible: Config.problems.length > 1
            text: Config.problems.length
            color: Theme.text
        }
    }

    peekWidth: Theme.card("S")
    peekHeight: Theme.px(40) + (peek ? peek.partsHeight : 0) + Theme.px(12) + Theme.px(12) + Theme.px(30) + Theme.px(10)
    property bool sure: false           // reset: a second click within a few seconds
    Timer { id: unsure; interval: 4000; onTriggered: root.sure = false }
    peekView: Component { Item {
        readonly property real partsHeight: list.height + footer.implicitHeight     // (the pill's size from it)
        width: root.peekWidth; height: root.peekHeight
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Language.t("configCheck.config")
        }
        // the keyboard (elements/CardNavigation.js): placed by hand: the button in the box's top row, the
        // problems, the buttons that put it right
        readonly property string cardLayout: "list"
        CardHeaderRow {
            pill: root
            ActionButton {
            label: Language.t("configCheck.open_your_config")
            accent: true
            onClicked: { root.dismiss(); Config.openConfig() }
            }
        }

        CardList {   // the problems
            id: list
            x: Theme.px(16); y: Theme.px(40)
            width: parent.width - Theme.px(32)
            spacing: Theme.space(2)
            announcePosition: true
            Repeater {
                model: Config.problems
                delegate: Column {
                    required property var modelData
                    width: list.width
                    spacing: Theme.space(0.5)
                    Text {
                        width: parent.width
                        text: root.textOf(modelData)
                        wrapMode: Text.Wrap
                        color: Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                    }
                    Text {
                        width: parent.width
                        text: root.whereOf(modelData)
                        elide: Text.ElideLeft
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }
        }

        Text {
            id: footer
            x: Theme.px(16); y: Theme.px(40) + list.height + Theme.px(12)
            width: parent.width - Theme.px(32)
            wrapMode: Text.Wrap
            text: Config.runningOn()
            color: Theme.textDim
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
        CardRow {   // put it right: the last version that worked, or the defaults (your file is backed up first)
            x: Theme.px(16); y: footer.y + footer.implicitHeight + Theme.px(10)
            spacing: Theme.space(2)
            ActionButton {
                visible: Config.canRestore
                label: Language.t("configCheck.restore_the_last_version_that_worked")
                onClicked: Config.restore()
            }
            ActionButton {
                label: root.sure ? Language.t("configCheck.sure_click_again") : Language.t("configCheck.reset_to_defaults")
                onClicked: {
                    if (!root.sure) { root.sure = true; unsure.restart(); return }
                    root.sure = false; Config.reset();
                }
            }
        }
    } }
}
