import QtQuick
import qs.elements
import qs.pills.updates

// UpdatesPill: pending package updates. In the bar: a package and how many (hidden when none).
// Hover: the list, repos and AUR, from → to; ↻ checks now, Update opens a terminal that runs the
// update (and checks again when it's done). Click pins the card. The checking is Updates.qml.
CardPill {
    id: root
    accessibleName: Language.t("updates.name")      // for screen readers

    // ── settings: defaults in UpdatesConfig.json, your own in config.json ──
    property string helper: "auto"
    property string terminal: ""
    property real checkEvery: 6         // (Updates.qml reads it: Config.settingsOf)

    // (a check that failed shows too: ⚠, its error on the card; else you'd never hear of it)
    shown: Updates.count > 0 || Updates.errors.length > 0

    readonly property int rowHeight: Theme.px(20)
    readonly property var rows: {           // headings and packages, for the list
        const out = [];
        if (Updates.repo.length) out.push({ heading: Language.t("updates.card.repositories", { count: Updates.repo.length }) });
        for (const p of Updates.repo) out.push(p);
        if (Updates.aur.length) out.push({ heading: "AUR · " + Updates.aur.length });
        for (const p of Updates.aur) out.push(p);
        return out;
    }
    readonly property int listHeight: Math.min(rows.length * rowHeight, 15 * rowHeight)

    tabInset: Theme.px(10)
    tab: TabRow {
        spacing: Theme.space(1.5)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            // a check that failed: a warning sign, not only its colour (colour-blind readers)
            text: Updates.errors.length ? Theme.icon("warning") : Theme.icon("updates")
            color: Updates.errors.length ? Theme.warning : Theme.text
            icon: true
            Badge { count: Updates.count }
        }
        Glyph {
            visible: Updates.count > 0
            anchors.verticalCenter: parent.verticalCenter
            text: Updates.count
            color: Theme.text
        }
    }

    peekWidth: Theme.card("S")
    peekHeight: Theme.px(34) + listHeight + Theme.px(8) + Theme.px(22) + Theme.px(10)
    peekView: Component { Item {
        width: root.peekWidth; height: root.peekHeight
        // the keyboard (elements/CardNavigation.js): its parts one under the other, placed by hand (the buttons
        // sit in the box's top row): the buttons, the list, when it was checked
        readonly property string cardLayout: "list"
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Language.t("updates.name")
        }
        CardHeaderRow {
            pill: root
            IconButton { hint: Language.t("updates.card.check_button");     // (not "Update": that's the button that installs them)
                anchors.verticalCenter: parent.verticalCenter
                icon: Theme.icon("refresh"); size: Theme.px(22); iconSize: Theme.px(12); fg: Theme.textDim
                opacity: Updates.checking ? 0.4 : 1
                onClicked: Updates.check(true)
            }
            ActionButton {
                anchors.verticalCenter: parent.verticalCenter
                label: Language.t("updates.card.update_button")
                accent: true
                onClicked: { root.dismiss(); Updates.update() }
            }
        }

        ListView {
            readonly property string cardLayout: "list"     // each update a row
            x: Theme.px(8); y: Theme.px(34)
            width: parent.width - Theme.px(16); height: root.listHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.rows
            delegate: Item {
                required property var modelData
                width: ListView.view.width; height: root.rowHeight
                // each update (and each group's heading) a stop: "firefox, från 133.0 till 134.0"
                readonly property bool navStop: true
                readonly property bool a11ySpeaks: true
                Accessible.role: modelData.heading !== undefined ? Accessible.Heading : Accessible.ListItem
                Accessible.name: modelData.heading !== undefined ? String(modelData.heading).replace(/\s+·\s+/g, ", ")
                               : Language.t("updates.card.package_spoken", { name: modelData.name ?? "", from: modelData.from ?? "", to: modelData.to ?? "" })
                Accessible.ignored: !visible
                Text {
                    visible: modelData.heading !== undefined
                    x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                    text: modelData.heading ?? ""
                    color: Theme.textDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
                }
                Text {
                    visible: modelData.heading === undefined
                    x: Theme.px(8); width: parent.width * 0.45; anchors.verticalCenter: parent.verticalCenter
                    text: modelData.name ?? ""
                    elide: Text.ElideRight
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                Text {
                    visible: modelData.heading === undefined
                    anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                    width: parent.width * 0.5; anchors.verticalCenter: parent.verticalCenter
                    horizontalAlignment: Text.AlignRight
                    text: (modelData.from ?? "") + "  →  " + (modelData.to ?? "")
                    elide: Text.ElideLeft
                    color: Theme.textFaint
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }
        }

        Text {   // when it was checked, or what went wrong
            readonly property bool navStop: visible && text !== ""
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.StaticText
            Accessible.name: text.replace(/\s+·\s+/g, ", ")
            Accessible.ignored: !visible
            x: Theme.px(16); y: Theme.px(34) + root.listHeight + Theme.px(8)
            width: parent.width - Theme.px(32); height: Theme.px(22)
            verticalAlignment: Text.AlignVCenter
            elide: Text.ElideRight
            text: Updates.checking ? Language.t("updates.card.checking")
                : Updates.errors.length ? Updates.errors.join(" · ")
                : Updates.checked ? Language.t("updates.card.checked", { time: DateTime.time(Updates.checked, root.dateTime) }) + (Updates.usedHelper ? " · " + Updates.usedHelper : "") : ""
            color: Updates.errors.length ? Theme.warning : Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    } }
}
