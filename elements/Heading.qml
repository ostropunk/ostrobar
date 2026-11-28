import QtQuick

// A section title on a card: small, bold, upper case (Settings, Mail, Search results, Output…).
Text {
    color: Theme.textDim
    font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
    font.capitalization: Font.AllUppercase
    font.letterSpacing: 1
}
