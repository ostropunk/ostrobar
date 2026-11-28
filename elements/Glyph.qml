import QtQuick

// A pill's text and icons: InkText (sized by what it draws, so a pill has the same room on both sides)
// in the bar's font. Use it for everything a pill's tab shows (tests/layout_test.py checks).
//     tab: Glyph { y: Math.round((parent.height - implicitHeight) / 2); text: Theme.icon("power"); icon: true }
InkText {
    property bool icon: false     // an icon: Theme.iconSize, a little bigger than the text
    font.family: Theme.font; font.pixelSize: icon ? Theme.iconSize : Theme.fontSize
}
