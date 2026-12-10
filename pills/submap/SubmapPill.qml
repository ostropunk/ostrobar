import QtQuick
import qs.elements
import qs.pills.submap

// hyprland/submap: the active submap's name, as a pill for any PillBox; gone when there's none.
ButtonPill {
    accessibleName: Language.t("submap.keybind_mode")      // for screen readers
    text: Submap.name
    shown: !away && Submap.name !== ""
    padding: Theme.space(2)
    hoverColor: textColor
    clickable: false
}
