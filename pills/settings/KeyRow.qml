import QtQuick
import qs.elements

Item {        // a shortcut: its keys, and what it does
    id: kr
    property string keys
    property string text
    property string note: ""
    readonly property bool navStop: true
    readonly property bool a11ySpeaks: true
    Accessible.role: Accessible.StaticText
    Accessible.name: keys + ": " + text + (note ? ". " + note : "")
    x: Theme.px(8); width: parent ? parent.width - Theme.px(16) : 0
    height: Math.max(keyText.height, what.height) + Theme.space(1)
    Text {
        id: keyText
        width: Theme.px(150)
        text: kr.keys
        wrapMode: Text.Wrap
        color: Theme.accent
        font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
    }
    Text {
        id: what
        x: keyText.width + Theme.space(2); width: kr.width - x
        text: kr.text + (kr.note ? "  ·  " + kr.note : "")
        wrapMode: Text.Wrap
        color: Theme.text
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
}
