// The test window of tests/glyphs.sh: lines of text drawn with InkText, each logging what it
// measured. glyphs.sh runs it from a folder of its own with elements/InkText.qml copied in beside it
// (Quickshell loads nothing from outside a config's folder) and compares with the pixels drawn.
import Quickshell
import Quickshell.Wayland
import QtQuick

ShellRoot {
    PanelWindow {
        anchors { top: true; left: true }
        WlrLayershell.layer: WlrLayer.Overlay
        WlrLayershell.namespace: "ostrobar-glyphs-test"
        exclusionMode: ExclusionMode.Ignore
        implicitWidth: 400; implicitHeight: 28 * lines.count
        color: "black"
        Column {
            Repeater {
                id: lines
                model: {
                    // icons (in the font and from a fallback one), digits, letters with marks, other
                    // scripts (Japanese, Arabic right to left), an emoji, an icon with words
                    const texts = ["⏻", "\u{f0425}", "\u{f0493}", "\u{f0349}", "17:32", "Ägg ÅÄÖ", "Wij", "日本語",
                                   "🎃", "مرحبا", "\u{f455} 11-27", "\u{f0ee0} 12%"];
                    const fonts = (Quickshell.env("GLYPHS_FONTS") || "Hurmit Nerd Font,monospace").split(",");
                    const out = [];
                    for (const f of fonts) for (const t of texts) out.push({ text: t, font: f });
                    return out;
                }
                delegate: Item {
                    required property var modelData
                    required property int index
                    width: 400; height: 28
                    InkText {
                        id: t
                        x: 100; y: 5
                        text: modelData.text
                        font.family: modelData.font; font.pixelSize: 14
                        color: "white"
                    }
                    // logged once it has settled (the metrics follow the font)
                    Timer {
                        running: true; interval: 1500
                        onTriggered: console.log("GLYPH " + JSON.stringify({ i: index, font: modelData.font,
                            text: [...modelData.text].map(c => c.codePointAt(0).toString(16)).join(" "), width: t.implicitWidth }))
                    }
                }
            }
        }
    }
}
