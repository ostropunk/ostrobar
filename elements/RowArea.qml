import QtQuick

// The click and hover area of a row in a list with gaps between its rows (a ListView's or a
// Column's `spacing`): it fills the row and reaches halfway into the gap above and below, so the
// pointer stays a hand all the way down the list. A plain MouseArea leaves the gaps to the list:
// moving down it, the pointer switched hand / arrow / hand at every row (the mail client's list).
//   delegate: Rectangle { … RowArea { id: ra; onClicked: … } }      (hover: ra.containsMouse)
// tests/structure_test.py: a spaced list's rows use this, not a MouseArea that fills them.
MouseArea {
    // the gap: the ListView's the row is a delegate of, else its parent's (a Column, a CardList)
    readonly property real gap: parent ? (parent.ListView.view ? parent.ListView.view.spacing
                                         : parent.parent && parent.parent.spacing !== undefined ? parent.parent.spacing : 0) : 0
    anchors.fill: parent
    anchors.topMargin: -Math.floor(gap / 2)
    anchors.bottomMargin: -Math.ceil(gap / 2)
    hoverEnabled: true
    cursorShape: Qt.PointingHandCursor
}
