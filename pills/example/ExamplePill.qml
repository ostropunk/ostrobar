import QtQuick
import qs.elements
// import qs.pills.example      ← its own folder, once it has a backend (a singleton like Example.qml)

// ExamplePill: a template for a new pill, with no use of its own. It shows `text` in the bar and
// a small card on hover. How to make a new pill from it: README.md in this folder.
CardPill {
    id: root
    accessibleName: Language.t("example.example")      // for screen readers

    // ── settings: the defaults are in ExampleConfig.json, the user's own values in config.json ──
    property string text: "Example"

    // ── its own look (optional): themes/default.json in this folder, and themes/<scheme>/<variant>.json
    // for one theme (see themes/gruvbox/dark.json) ──
    PillTheme { id: look; name: "example" }

    // ── in the bar ──
    tab: TabRow {
        spacing: Theme.space(1.5)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: look.icon("example")
            color: look.color("icon")
        }
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: root.text
            color: Theme.text
        }
    }

    // ── on hover: a card growing out of the box ──
    peekWidth: Theme.card("XS"); peekHeight: Theme.px(84)
    peekView: Component { Item {
        CardHeading { pill: root; text: root.text }   // the card's title, beside the box's tabs
        Text {
            x: Theme.px(16); y: Theme.px(44)
            text: Language.t("example.a_template_for_a_new_pill")
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fontSize
        }
    } }
}
