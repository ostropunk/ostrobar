import QtQuick
import Quickshell.Networking
import qs.elements

// Is the computer online? NetworkManager's own connectivity check, as a pill for any PillBox.
// Globe in the text colour = online, yellow = limited / needs a login page, red = offline.
// Hover to see it in words (always shown when something's wrong).
ButtonPill {
    id: root
    accessibleName: Language.t("network.name")      // for screen readers
    readonly property int connectivity: Networking.connectivity
    readonly property string label: connectivity === NetworkConnectivity.Full ? Language.t("network.state.online")
                                  : connectivity === NetworkConnectivity.Portal ? Language.t("network.state.login_needed")
                                  : connectivity === NetworkConnectivity.Limited ? Language.t("network.state.limited")
                                  : connectivity === NetworkConnectivity.None ? Language.t("network.state.offline")
                                  : Language.t("network.state.checking")
    readonly property color tint: connectivity === NetworkConnectivity.Full ? Theme.text
                                : connectivity === NetworkConnectivity.None ? Theme.error
                                : connectivity === NetworkConnectivity.Unknown ? Theme.textDim
                                : Theme.warning
    icon: Theme.icon("network")
    iconColor: tint
    hoverColor: tint
    text: hovered || connectivity !== NetworkConnectivity.Full ? label : ""
    padding: Theme.space(2)
    Behavior on width { NumberAnimation { duration: Theme.ms(160); easing.type: Easing.OutCubic } }
}
