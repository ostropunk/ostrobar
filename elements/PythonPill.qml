import QtQuick
import Quickshell
import Quickshell.Io

// A pill written in Python: pills/<name>/pill.py, with no QML of its own. The script prints what
// to show as JSON lines (each line the whole state) and gets what happens on stdin; this draws it
// in the theme. The contract and a helper module: elements/scripts/ostrobar.py, docs/reference/framework.md
// "A pill in Python". ConfigBox makes one of these for a pill folder with a pill.py and no
// <Name>Pill.qml.
//
//   script → bar   {"text": "42%", "icon": "", "color": "warning", "hidden": false,
//                   "card": {"title": "Disks", "width": 320, "items": [{"type": "row", …}, …]}}
//   bar → script   {"event": "open"}                        the card opened
//                  {"event": "click", "button": "middle"}   a click it doesn't pin with
//                  {"event": "action", "action": "refresh"} a button on the card (or a clickable row)
//                  {"event": "action", "action": "wifi", "value": true}   a toggle, a slider (its new value)
//
// The script gets its settings (<Name>Config.json's, with config.json's over them) in
// OSTROBAR_SETTINGS as JSON, and the bar's language in OSTROBAR_LANG. It's started again when
// it stops with an error, when pill.py changes, and when the bar's language does. What it writes to stderr goes to the log, and
// the last lines show on its card while it isn't running.
CardPill {
    id: root

    required property string type           // the pill's folder name
    property var settings: ({})
    property var output: ({})              // the script's last line (not `state`: that's Item's)
    property var errors: []                  // its last stderr lines
    property bool failed: false              // stopped with an error: waiting to start again

    readonly property string script: Quickshell.shellPath(`pills/${type}/pill.py`)
    readonly property var card: output.card ?? null
    // for screen readers: the script's "name" for the pill, else its card's title, else its folder
    accessibleName: output.name || card?.title || type
    // an item's own words for a screen reader ("spoken"), else what it shows
    function spokenOf(d, shown) { return d.spoken !== undefined ? String(d.spoken) : shown }

    function send(obj) { if (proc.running) proc.write(JSON.stringify(obj) + "\n") }
    // a theme colour by role or hue ("accent", "warning", "green"…), or a colour as it is ("#83c092")
    function colorOf(name, fallback) {
        if (!name) return fallback;
        const c = Theme[name];
        return c !== undefined && typeof c !== "function" ? c : name;
    }
    function iconOf(name) { return name ? Theme.icon(name, name) : "" }   // an icon of the theme's, or the glyph itself
    // a slider used on a card that's only hovered: pin it, so it stays while in use (no keyboard
    // claim: that would take the pointer's press away mid-drag; arrows reach it through Super+B)
    function pinForInput() { if (!pinned) pin() }
    // A Repeater's model: the items' kinds in order, and a new array only when they change. Each
    // line from the script is the whole state, but a new model would make every item again (a slider
    // let go mid-drag, the keyboard's place lost, a list scrolled back); kept, each item takes its
    // new entry by index and redraws in place.
    function kindsOf(list, fallback) { return (list ?? []).map(e => String(e?.type ?? fallback)) }
    function sameOr(old, next) { return old.length === next.length && old.every((k, i) => k === next[i]) ? old : next }
    // the entry at i for an item of that kind (for the moment the kinds change: nothing)
    function entryAt(list, i, kind, fallback) { const e = (list ?? [])[i]; return e && String(e.type ?? fallback) === kind ? e : ({}) }

    // what the card shows: the script's items, or its last errors while it's stopped
    readonly property var cardItems: failed ? errors.map(e => ({ type: "text", text: e, style: "dim" })) : (card?.items ?? [])
    property var cardKinds: []
    onCardItemsChanged: cardKinds = sameOr(cardKinds, kindsOf(cardItems, "text"))

    shown: failed || (!output.hidden && (output.text || output.icon) ? true : false)
    acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
    onClicked: m => {
        // left pins the card (CardPill); without a card, and for the other buttons, the script hears it
        if (m.button === Qt.LeftButton && (root.card || root.failed)) return;
        m.accepted = true;
        send({ event: "click", button: m.button === Qt.MiddleButton ? "middle" : m.button === Qt.RightButton ? "right" : "left" });
    }
    onOpenChanged: if (open) send({ event: "open" })

    Process {
        id: proc
        command: ["python3", root.script]
        environment: ({
            OSTROBAR_SETTINGS: JSON.stringify(root.settings),
            OSTROBAR_LANG: Language.lang,
            PYTHONPATH: Quickshell.shellPath("elements/scripts"),
            PYTHONDONTWRITEBYTECODE: "1"
        })
        stdinEnabled: true
        running: true
        stdout: SplitParser {
            onRead: line => {
                try { root.output = JSON.parse(line) ?? {}; root.failed = false }
                catch (e) { console.warn(`${root.type}: not JSON: ${line.slice(0, 200)}`) }
            }
        }
        stderr: SplitParser {
            onRead: line => {
                console.warn(`${root.type}: ${line}`);
                root.errors = root.errors.concat([line]).slice(-6);
            }
        }
        onExited: code => {
            if (code === 0) return;              // done: what it showed last stays
            root.failed = true;
            again.interval = Math.min(again.interval * 2, 60000);
            again.restart();
        }
        onRunningChanged: if (running) root.errors = []
    }
    Timer { id: again; interval: 2500; onTriggered: proc.running = true }
    Timer { interval: 30000; running: proc.running; onTriggered: again.interval = 2500 }   // ran a while: quick restarts again

    // a change to pill.py starts it again, and so does another language (its pill.t texts)
    function restart() { proc.running = false; root.failed = false; again.interval = 2500; Qt.callLater(() => proc.running = true) }
    FileView {
        path: root.script
        watchChanges: true
        printErrors: false
        onFileChanged: root.restart()
    }
    Connections { target: Language; function onLangChanged() { root.restart() } }

    // ── in the bar ──
    tab: TabRow {
        spacing: Theme.space(1.5)
        Glyph {
            visible: text !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: root.failed ? Theme.icon("warning", "!") : root.iconOf(root.output.icon)
            color: root.failed ? Theme.warning : root.colorOf(root.output.color, Theme.text)
            icon: true
        }
        Glyph {
            visible: text !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: root.failed ? "" : String(root.output.text ?? "")
            color: Theme.text
        }
    }

    // ── the card: the script's items, one under the other ──
    // the card's width: a standard one by name ("S"), or px at 100 % (scaled with the look's Size)
    peekWidth: root.failed ? Theme.card("S") : typeof card?.width === "string" ? Theme.card(card.width)
             : typeof card?.width === "number" ? Theme.px(card.width) : Theme.card("XS")
    peekHeight: Theme.px(34) + items.implicitHeight + Theme.px(12)
    peek: (root.card || root.failed) ? view : null
    Item {
        id: view
        width: root.peekWidth; height: root.peekHeight
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: root.failed ? Language.t("bar.stopped", { type: root.type }) : (root.card?.title ?? root.type)
        }
        CardList {   // the items top to bottom (the keyboard: elements/CardNavigation.js)
            id: items
            x: Theme.px(16); y: Theme.px(38)
            width: parent.width - Theme.px(32)
            spacing: Theme.space(1.5)
            Repeater {
                model: root.cardKinds
                delegate: Loader {
                    required property string modelData
                    required property int index
                    width: items.width
                    sourceComponent: root.kinds[modelData] ?? textItem
                    readonly property var entry: root.entryAt(root.cardItems, index, modelData, "text")      // what the item draws (its `d`)
                }
            }
        }
    }

    readonly property var kinds: ({ text: textItem, heading: headingItem, row: rowItem, bar: barItem,
                                   buttons: buttonsItem, separator: separatorItem, toggle: toggleItem,
                                   slider: sliderItem, list: listItem })

    Component {
        id: textItem
        Text {
            readonly property var d: parent?.entry ?? ({})
            width: parent ? parent.width : 0
            text: String(d.text ?? "")
            // a stop for the keyboard, said aloud (every item of a card is, but a separator)
            readonly property bool navStop: visible && text !== ""
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.StaticText
            Accessible.name: root.spokenOf(d, Accessibility.clean(text))
            Accessible.ignored: !visible
            wrapMode: Text.Wrap
            color: root.colorOf(d.color, d.style === "dim" ? Theme.textDim : d.style === "soft" ? Theme.textSoft : Theme.text)
            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: d.style === "bold"
        }
    }
    Component {
        id: headingItem
        Heading {
            readonly property var d: parent?.entry ?? ({})
            topPadding: Theme.space(1); text: String(d.text ?? "")
            readonly property bool navStop: visible
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.Heading
            Accessible.name: root.spokenOf(d, Accessibility.clean(text))
            Accessible.ignored: !visible
        }
    }
    Component {
        id: rowItem
        Item {
            id: row
            readonly property var d: parent?.entry ?? ({})
            width: parent ? parent.width : 0; height: Theme.px(20)
            // "label, value"; a stop of its own unless it's clickable (then its mouse area is)
            readonly property bool navStop: visible && !d.action
            readonly property bool a11ySpeaks: true
            Accessible.role: d.action ? Accessible.Button : Accessible.StaticText
            Accessible.name: root.spokenOf(d, [Accessibility.clean(String(d.label ?? "")), Accessibility.clean(String(d.value ?? ""))].filter(x => x).join(", "))
            Accessible.ignored: !visible
            Rectangle {     // a clickable row: hovered
                visible: !!row.d.action && rowArea.containsMouse
                x: -Theme.px(6); width: parent.width + Theme.px(12); height: parent.height; radius: Theme.px(5)
                color: Theme.bgSelect
            }
            MouseArea {
                id: rowArea
                anchors.fill: parent
                enabled: !!row.d.action
                hoverEnabled: true
                cursorShape: row.d.action ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: root.send({ event: "action", action: row.d.action })
            }
            Text {
                id: rowIcon
                visible: text !== ""
                width: visible ? Theme.px(20) : 0
                anchors.verticalCenter: parent.verticalCenter
                text: root.iconOf(row.d.icon)
                color: root.colorOf(row.d.color, Theme.textSoft)
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
            }
            Text {
                x: rowIcon.width
                width: parent.width * 0.5 - x
                anchors.verticalCenter: parent.verticalCenter
                text: String(row.d.label ?? "")
                elide: Text.ElideRight
                color: Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            Text {
                anchors.right: parent.right
                width: parent.width * 0.5
                anchors.verticalCenter: parent.verticalCenter
                horizontalAlignment: Text.AlignRight
                text: String(row.d.value ?? "")
                elide: Text.ElideLeft
                color: root.colorOf(row.d.color, Theme.text)
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
        }
    }
    Component {
        id: barItem
        Column {
            id: meter
            readonly property var d: parent?.entry ?? ({})
            width: parent ? parent.width : 0
            readonly property bool navStop: visible
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.ProgressBar
            Accessible.name: root.spokenOf(d, Accessibility.label(String(d.label ?? ""), String(d.text ?? Math.round((d.value ?? 0) * 100) + " %")))
            Accessible.ignored: !visible
            spacing: Theme.space(0.5)
            Item {
                width: parent.width; height: Theme.px(16)
                Text {
                    text: String(meter.d.label ?? "")
                    color: Theme.textSoft
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                Text {
                    anchors.right: parent.right
                    text: String(meter.d.text ?? Math.round((meter.d.value ?? 0) * 100) + "%")
                    color: Theme.textDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }
            Rectangle {
                width: parent.width; height: Theme.px(6); radius: Theme.px(3)
                color: Theme.bgHigh
                Rectangle {
                    width: parent.width * Math.max(0, Math.min(1, meter.d.value ?? 0)); height: parent.height; radius: Theme.px(3)
                    color: root.colorOf(meter.d.color, Theme.accent)
                    Behavior on width { NumberAnimation { duration: Theme.anim } }
                }
            }
        }
    }
    Component {
        id: buttonsItem
        CardFlow {   // ←/→ along the buttons, ↑/↓ line to line
            id: buttons
            readonly property var d: parent?.entry ?? ({})
            width: parent ? parent.width : 0
            spacing: Theme.space(1.5)
            topPadding: Theme.space(1)
            Repeater {
                model: (buttons.d.buttons ?? []).length      // a number: the same count keeps the buttons
                delegate: ActionButton {
                    required property int index
                    readonly property var modelData: buttons.d.buttons?.[index] ?? ({})
                    label: (modelData.icon ? root.iconOf(modelData.icon) + "  " : "") + String(modelData.label ?? "")
                    accessibleName: modelData.spoken !== undefined ? String(modelData.spoken) : ""
                    accent: !!modelData.accent
                    onClicked: root.send({ event: "action", action: modelData.action ?? modelData.label ?? "" })
                }
            }
        }
    }
    Component {
        id: toggleItem
        Item {
            id: tog
            readonly property var d: parent?.entry ?? ({})
            // what was asked for, shown until the script shows it (or something else)
            property var asked: null
            onDChanged: asked = null
            readonly property bool on: asked ?? !!d.on
            width: parent ? parent.width : 0; height: Theme.px(22)
            readonly property bool a11ySpeaks: true      // "its label, on / off"
            Accessible.role: Accessible.Button
            Accessible.name: root.spokenOf(d, Accessibility.clean(String(d.label ?? "")))
            Accessible.checkable: true
            Accessible.checked: tog.on
            Accessible.ignored: !visible
            Accessible.onPressAction: { tog.asked = !tog.on; root.send({ event: "action", action: tog.d.action, value: tog.asked }) }
            Text {
                id: togIcon
                visible: text !== ""
                width: visible ? Theme.px(20) : 0
                anchors.verticalCenter: parent.verticalCenter
                text: root.iconOf(tog.d.icon)
                color: Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
            }
            Text {
                x: togIcon.width
                width: parent.width - x - track.width - Theme.px(8)
                anchors.verticalCenter: parent.verticalCenter
                text: String(tog.d.label ?? "")
                elide: Text.ElideRight
                color: Theme.text
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            Rectangle {
                id: track
                anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                width: Theme.px(30); height: Theme.px(16); radius: Theme.px(8)
                color: tog.on ? Theme.accent : Theme.bgHigh
                Behavior on color { ColorAnimation { duration: Theme.anim } }
                Rectangle {
                    y: Theme.px(2); x: tog.on ? parent.width - width - 2 : 2
                    width: Theme.px(12); height: Theme.px(12); radius: Theme.px(6)
                    color: tog.on ? Theme.textOnAccent : Theme.textDim
                    Behavior on x { NumberAnimation { duration: Theme.anim } }
                }
            }
            MouseArea {
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: { tog.asked = !tog.on; root.send({ event: "action", action: tog.d.action, value: tog.asked }) }
            }
        }
    }
    Component {
        id: sliderItem
        Column {
            id: sl
            readonly property var d: parent?.entry ?? ({})
            property var moving: null           // the value while it's being moved (and until shown back)
            onDChanged: if (!knob.pressed) moving = null
            readonly property real now: moving ?? Number(d.value ?? 0)
            width: parent ? parent.width : 0
            spacing: Theme.space(0.5)
            Item {
                width: parent.width; height: Theme.px(16)
                Text {
                    text: String(sl.d.label ?? "")
                    color: Theme.textSoft
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                Text {
                    anchors.right: parent.right
                    text: sl.moving !== null || sl.d.text === undefined ? String(Math.round(sl.now * 100) / 100) : String(sl.d.text)
                    color: Theme.textDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }
            Slider {
                id: knob
                width: parent.width
                from: Number(sl.d.min ?? 0); to: Number(sl.d.max ?? 100); stepSize: Number(sl.d.step ?? 1) || 1
                value: sl.now
                accessibleName: root.spokenOf(sl.d, Accessibility.clean(String(sl.d.label ?? "")))   // what it sets, then its value
                accessibleValue: sl.moving === null && sl.d.text !== undefined ? String(sl.d.text) : ""
                accent: root.colorOf(sl.d.color, Theme.accent)
                onPressedChanged: if (pressed) root.pinForInput()
                onMoved: v => sl.moving = v
                onReleased: if (sl.moving !== null) root.send({ event: "action", action: sl.d.action, value: sl.moving })
            }
        }
    }
    Component {
        id: listItem
        Flickable {
            id: list
            readonly property var d: parent?.entry ?? ({})
            readonly property int rowH: Theme.control
            width: parent ? parent.width : 0
            height: Math.min((d.items ?? []).length, Math.max(1, d.show ?? 8)) * rowH
            contentHeight: rows.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            property var rowKinds: []
            function sync() { rowKinds = root.sameOr(rowKinds, root.kindsOf(d.items, "row")) }
            onDChanged: sync()
            Component.onCompleted: sync()
            CardList {   // its rows, ↑/↓
                id: rows
                width: list.width
                spacing: 0
                Repeater {
                    model: list.rowKinds
                    delegate: Loader {
                        required property string modelData
                        required property int index
                        width: rows.width; height: list.rowH
                        sourceComponent: root.kinds[modelData] ?? rowItem
                        readonly property var entry: root.entryAt(list.d.items, index, modelData, "row")
                    }
                }
            }
        }
    }
    Component {
        id: separatorItem
        Item {
            width: parent ? parent.width : 0; height: Theme.px(7)
            Rectangle { y: Theme.px(3); width: parent.width; height: Theme.px(1); color: Theme.bgHigh }
        }
    }
}
