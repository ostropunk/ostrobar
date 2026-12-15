import QtQuick
import qs.elements

Text {      // a hint under a section; a stop of its own, so it's read too
    readonly property bool navStop: visible && text !== ""
    readonly property bool a11ySpeaks: true
    Accessible.role: Accessible.StaticText
    Accessible.name: text.replace(/\s+·\s+/g, ", ")
    Accessible.ignored: !visible
    x: Theme.px(8); width: parent ? parent.width - Theme.px(16) : 0
    wrapMode: Text.WordWrap
    color: Theme.textFaint
    font.family: Theme.font; font.pixelSize: Theme.fs("small")
}
