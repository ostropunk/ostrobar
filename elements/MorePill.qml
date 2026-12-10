import QtQuick
import qs.elements

// ⋯: the bar's second row, the boxes it has moved there for lack of room (config.json "giveWay",
// "hide <box or pill>": the whole box moves). The row comes up under the bar, over the windows (it
// reserves no room), with each box in its own section (left, centre, right) as it would be in the bar.
// Hover: it shows, and stays while the pointer is on ⋯ or in the row (Bar.qml closes it a moment after
// it leaves both). Click: it stays open until ⋯ is clicked again. Bar.qml puts one at the inner end
// of the left row and one of the right row; only the one where the first box moved shows.
ButtonPill {
    id: root
    property string side: "left"            // which row's end it's at ("left" / "right")
    readonly property var bar: box?.window ?? null
    objectName: "more"                      // (ipc call bar pills)
    // for screen readers: "More: music, lock keys"
    accessibleName: Language.t("bar.more") + (bar && bar.moreNames ? ": " + bar.moreNames : "")
    icon: Theme.icon("more")
    shown: !!bar && bar.moreBoxes.length > 0 && bar.moreSide === side
    active: !!bar && bar.moreOpen
    onHoveredChanged: if (bar) bar.moreButtonHovered = hovered
    onClicked: if (bar) bar.toggleMorePinned()
}
