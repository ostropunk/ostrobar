import QtQuick
import qs.elements

// a setting you can leave out, in a FormRow: one chip that says on or off ("på" / "av"); a screen
// reader hears the row's name with it ("Vim-tangenter, på")
Chip {
    property string name                // the row's label
    property bool on
    signal turned(bool on)
    text: on ? Language.t("settings.on") : Language.t("settings.off")
    accessibleName: name
    selected: on
    accent: Theme.accent
    onClicked: turned(!on)
}
