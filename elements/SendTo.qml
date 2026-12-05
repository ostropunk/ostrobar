import QtQuick

// "Send to…": the receivers that take a parcel (Share.targets), as chips in a card; a click sends it
// there (Share.send). Nothing to send, or nobody takes it: the row isn't there.
//   SendTo { parcel: Share.geo(lat, lon, name); except: "map.show"; width: parent.width }
//   label: what the row starts with ("Send to"; two rows in one card say what each sends: "Place to")
//   onSent: receipt => …            (the receipt { to, id, ok, info }, to follow it up: Share.state / Share.withdraw)
Flow {
    id: st
    property var parcel: null
    property string except: ""             // the pill's own receiver (not offered to itself)
    property string label: L.t("Send to")
    signal sent(var receipt, string to)
    readonly property var targets: parcel ? Share.targets(parcel.type, except) : []
    visible: targets.length > 0
    spacing: Theme.space(1.5)
    Text {
        height: Theme.px(22); verticalAlignment: Text.AlignVCenter
        text: st.label
        color: Theme.textFaint
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
    Repeater {
        model: st.targets
        Chip {
            required property var modelData
            height: Theme.px(22)
            toggles: false
            text: (modelData.icon ? Theme.icon(modelData.icon) + "  " : "") + modelData.label
            accessibleName: L.t("Send %1 to: %2", st.parcel?.label ?? "", modelData.label)
            onClicked: { const to = modelData.id; st.sent(Share.send(st.parcel, to), to) }
        }
    }
}
