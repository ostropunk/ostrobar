import QtQuick
import qs.elements

// ⚙ → Keyboard shortcuts: one action of keys.json (elements/KeyMap.qml): what it does, its keys as chips
// (Enter or a click takes one off), + to add one by pressing it (SettingsPill.listenFor), and what
// keys.py's check says of it. Its own file, not an inline component: an inline one new in an update
// isn't found when a running bar reloads in place.
Item {
    id: ke
    property var settings           // the settings pill (keyWaiting, listenFor)
    property string keyPart
    property string keyAction
    readonly property var bound: { KeyMap.data; return KeyMap.keysOf(keyPart, keyAction) }
    readonly property bool waiting: ke.settings?.keyWaiting === keyPart + "/" + keyAction
    // the bar's own navigation keeps a key for each action: else the bar can't be driven any more
    readonly property bool keepOne: keyPart === "bar"
    readonly property var issues: KeyMap.problems.filter(p => p.vars?.action === keyAction && p.text !== "bar.problem.keys_not_loaded")
    x: Theme.px(8); width: parent ? parent.width - Theme.px(16) : 0
    height: kcol.height + Theme.space(1)
    Column {
        id: kcol
        width: ke.width
        spacing: Theme.space(0.5)
        Item {
            width: kcol.width; height: Math.max(what.height, flow.height)
            Text {
                id: what
                width: Theme.px(170); height: Math.max(implicitHeight, Theme.control)
                verticalAlignment: Text.AlignVCenter
                text: KeyMap.label(ke.keyAction)
                wrapMode: Text.Wrap
                color: Theme.text
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            Flow {
                id: flow
                x: what.width + Theme.space(2); width: ke.width - x
                spacing: Theme.space(1)
                Repeater {
                    model: ke.bound
                    Chip {
                        required property string modelData
                        text: modelData
                        toggles: false
                        // (the only key of one of the bar's own: it stays, said so; still a stop, so it's heard)
                        readonly property bool stays: ke.keepOne && ke.bound.length === 1
                        accessibleName: Language.t(stays ? "settings.the_only_key" : "settings.remove_the_key", { key: modelData, action: KeyMap.label(ke.keyAction) })
                        onClicked: if (!stays) KeyMap.setKeys(ke.keyPart, ke.keyAction, ke.bound.filter(k => k !== modelData))
                    }
                }
                Text {
                    visible: ke.bound.length === 0 && !ke.waiting
                    height: Theme.control; verticalAlignment: Text.AlignVCenter
                    text: Language.t("settings.no_key")
                    color: Theme.textSoft
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                Chip {
                    text: ke.waiting ? Language.t("settings.press_a_key") : "+"
                    toggles: false
                    selected: ke.waiting
                    accessibleName: ke.waiting ? Language.t("settings.press_the_new_key", { action: KeyMap.label(ke.keyAction) })
                                               : Language.t("settings.add_a_key_to", { action: KeyMap.label(ke.keyAction) })
                    onClicked: ke.settings.listenFor(ke.keyPart, ke.keyAction)
                }
            }
        }
        Repeater {      // what the check says of it (keys.py: twice, hidden, taken in hyprland.lua …)
            model: ke.issues
            Text {
                required property var modelData
                readonly property bool navStop: true
                readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText
                Accessible.name: text
                x: what.width + Theme.space(2); width: kcol.width - x
                text: "⚠ " + Language.t(modelData.text, modelData.vars)
                wrapMode: Text.Wrap
                color: Theme.warning
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
        }
    }
}
