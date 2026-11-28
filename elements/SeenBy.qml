import QtQuick

// A pill telling its backend it's seen (elements/Seen.qml): SeenBy { key: "system"; on: root.seen }
QtObject {
    id: s
    required property string key
    property bool on: true
    onOnChanged: Seen.set(key, s, on)
    Component.onCompleted: Seen.set(key, s, on)
    Component.onDestruction: Seen.set(key, s, false)
}
