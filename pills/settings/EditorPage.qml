import QtQuick
import qs.elements

// Your own theme: a whole theme from one colour (ThemeEditor.qml), its own section so it starts at the
// top, from the theme on now. Leaving the section (or ⚙) keeps what you made as your theme "Current";
// Done keeps it now, Cancel puts back the theme you had. Both stay here, the editor starting again from
// the theme on (the section isn't changed under a theme that is changing).
CardList {
    id: ep
    property var pill              // SettingsPill
    width: parent ? parent.width : 0
    spacing: 0
    function again() { edLoader.active = false; Qt.callLater(() => edLoader.active = true) }
    CardRow {
        leftPadding: Theme.space(1.5); bottomPadding: Theme.space(1.5)
        spacing: Theme.space(1)
        Chip {
            toggles: false      // an action: a screen reader doesn't say on/off
            text: Language.t("settings.editor_done")
            onClicked: edLoader.item?.keep()
        }
        Chip {
            toggles: false
            text: Language.t("settings.cancel")
            onClicked: { edLoader.item?.cancel(); ep.again() }
        }
    }
    Loader {
        id: edLoader
        width: parent.width
        // saved by a name: the editor again, on the new theme, once its saving (a Process of its own) is done
        sourceComponent: Component { ThemeEditor { host: pill; width: edLoader.width; onDone: Qt.callLater(ep.again) } }
    }
}
