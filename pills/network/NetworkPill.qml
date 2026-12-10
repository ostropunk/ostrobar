import QtQuick
import Quickshell.Networking
import qs.elements

// Is the computer online? NetworkManager's own connectivity check, as a pill for any PillBox.
// Globe in the text colour = online, yellow = limited / needs a login page, red = offline.
// Hover to see it in words (always shown when something's wrong).
ButtonPill {
    id: seg
    accessibleName: L.t("network.name")      // for screen readers
    readonly property int state: Networking.connectivity
    readonly property string label: state === NetworkConnectivity.Full ? L.t("network.state.online")
                                  : state === NetworkConnectivity.Portal ? L.t("network.state.login_needed")
                                  : state === NetworkConnectivity.Limited ? L.t("network.state.limited")
                                  : state === NetworkConnectivity.None ? L.t("network.state.offline")
                                  : L.t("network.state.checking")
    readonly property color tint: state === NetworkConnectivity.Full ? Theme.text
                                : state === NetworkConnectivity.None ? Theme.error
                                : state === NetworkConnectivity.Unknown ? Theme.textDim
                                : Theme.warning
    icon: Theme.icon("network")
    iconColor: tint
    hoverColor: tint
    text: hovered || state !== NetworkConnectivity.Full ? label : ""
    padding: Theme.space(2)
    Behavior on width { NumberAnimation { duration: Theme.ms(160); easing.type: Easing.OutCubic } }
}
