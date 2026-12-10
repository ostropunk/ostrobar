import QtQuick

// "Send to…": the receivers that take a parcel (Share.targets), as chips in a card; a click sends it
// there (Share.send). Where the pill sent that kind of thing last comes first (Share remembers it by
// the parcel's `from`). Only one taker: one button that says it all ("Event to Alarm"). Nothing to
// send, or nobody takes it: the row isn't there.
//   SendTo { from: "calendar"; parcel: Share.geo(lat, lon, name); except: "map.show"; width: parent.width }
//   from: the pill it's in (required): Share remembers where it sent things by it
//   label: what the row starts with ("Send to"; two rows in one card say what each sends: "Place to")
//   onSent: receipt => …            (the receipt { to, id, ok, info }, to follow it up: Share.state / Share.withdraw)
Flow {
    id: st
    required property string from
    property var parcel: null
    readonly property var sending: parcel ? Object.assign({ from: from }, parcel) : null   // (the parcel's own from wins)
    property string except: ""             // the pill's own receiver (not offered to itself)
    property string label: Language.t("bar.send_to")
    signal sent(var receipt, string to)
    readonly property var targets: sending ? Share.targets(sending.type, except, sending.from) : []
    readonly property bool one: targets.length === 1
    visible: targets.length > 0
    spacing: Theme.space(1.5)
    Text {
        visible: !st.one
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
            text: (modelData.icon ? Theme.icon(modelData.icon) + "  " : "") + (st.one ? Language.t("bar.send_to_target", { action: st.label, target: modelData.label }) : modelData.label)
            accessibleName: Language.t("bar.send_to_2", { parcel: st.parcel?.label ?? "", label: modelData.label })
            onClicked: { const to = modelData.id; st.sent(Share.send(st.sending, to), to) }
        }
    }
}
