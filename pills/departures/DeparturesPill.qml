import QtQuick
import Quickshell
import Quickshell.Hyprland
import qs.elements
import qs.pills.departures

// A departure board for your stop, from the provider in the settings (Departures.qml), laid out
// like a station's departure board, in the theme's colours. Same behaviour as the other widgets:
//   pill   : next departure you can still make (given your walking time) + "leave in …"
//   hover  : card drops down, growing leftwards — Departures and Trip tabs
//   click  : pins it open (needed for typing); click outside / Esc closes
CardPill {
    id: root
    accessibleName: Language.t("departures.departures")      // for screen readers
    // … the next one in words ("40 mot Tumba, om 6 minuter, gå om 1 minut"), not "40 Tumba 6 min 1m"
    accessibleValue: next ? depSpoken(next, false) : ""
    // in whole words for screen readers: "om 6 minuter" / "om 1 minut" / "nu"
    function inSpoken(ms) {
        const m = Math.floor((ms - Departures.now) / 60000);
        return m < 1 ? Language.t("departures.now_2") : m >= 60 ? DateTime.time(ms, root.dateTime) : Language.t("departures.in_minutes", { count: m });
    }
    function leaveSpoken(ms) {
        const m = Math.floor((Departures.leaveAt(ms) - Departures.now) / 60000);
        return m < 1 ? Language.t("departures.go_now") : Language.t("departures.leave_in_minutes", { count: m });
    }
    function changesText(n) { return n === 0 ? Language.t("departures.direct") : Language.t("departures.changes", { count: n }) }
    // a trip as a screen reader says it: when, how long, the changes, the lines, when to leave
    function tripSpoken(j) {
        const legs = j.legs.filter(l => !l.walk || l.dep !== l.arr).map(l => l.walk ? Language.t("departures.walk") : l.line).filter(x => x);
        const leave = Math.floor((Departures.leaveAt(j.dep) - Departures.now) / 60000);
        return [Language.t("departures.to", { departs: DateTime.time(j.dep, root.dateTime), arrives: DateTime.time(j.arr, root.dateTime) }),
                Language.t("departures.minutes", { count: j.duration }), changesText(j.changes),
                legs.join(", "), j.best ? Language.t("departures.best") : "",
                leave < -1 ? Language.t("departures.won_t_make_it") : leave < 1 ? Language.t("departures.go_now")
                : leave > 60 ? Language.t("departures.leave", { time: DateTime.time(Departures.leaveAt(j.dep), root.dateTime) })
                : Language.t("departures.leave_in_minutes", { count: leave })].filter(x => x).join(", ");
    }
    // a departure as a screen reader says it; full: with its time, delay, platform and disruptions
    function depSpoken(d, full) {
        if (!d) return "";
        const parts = [Language.t("departures.towards", { line: d.line, destination: d.destination })];
        if (d.cancelled) parts.push(Language.t("departures.cancelled"));
        else {
            parts.push(inSpoken(d.expected));
            if (full) parts.push(DateTime.time(d.scheduled, root.dateTime));
            if (full && d.delay > 0) parts.push(Language.t("departures.minutes_late", { count: d.delay }));
            if (full && d.platform) parts.push(root.platformText(d));
            if (Departures.walk > 0) parts.push(d.expected - Departures.now >= Departures.walk * 60000 - 30000 ? leaveSpoken(d.expected) : Language.t("departures.won_t_make_it"));
            if (full && d.deviations.length) parts.push(d.deviations.join(". "));
        }
        return parts.join(", ");
    }

    // settings (DeparturesConfig.json; set them in config.json)
    property string provider: "sl"
    property var stop: ""                    // your home stop: { provider, id, tripId, name } (Departures.home)
    property string lineColors: "official"   // "official": a line's own colour when the provider sends it; "theme": by kind

    // ── its own look, the departure board: themes/default.json in this folder (following the theme
    // by default; a file named after a theme can make it a real board) ──
    PillTheme { id: look; name: "departures" }
    readonly property color board: look.color("board")
    readonly property color amber: look.color("text")         // main text
    readonly property color amberDim: look.color("textDim")   // secondary text
    readonly property color amberFaint: look.color("chip")    // chips, hover
    readonly property color alert: look.color("alert")
    readonly property color rule: look.color("rule")
    readonly property color accent: look.color("time")        // countdowns and times, a nod to the boards

    // a line's colour, for a departure, a trip's leg or a line chip ({ line, mode, look?, color?, textColor? }):
    //   1. a look colour the provider names (SL's metro: metroBlue, metroRed, metroGreen: themes/)
    //   2. the line's own colour, when the provider sends one (and lineColors is "official")
    //   3. by kind: the look's metro, train, bus, boat; trams get an outline
    function lineFill(it) {
        if (!it) return "transparent";
        if (it.look) return look.color(it.look);
        if (lineColors !== "theme" && it.color) return it.color;
        return ({ METRO: look.color("metro"), TRAIN: look.color("train"), BUS: look.color("bus"),
                  SHIP: look.color("boat"), FERRY: look.color("boat") })[it.mode] ?? "transparent";
    }
    // where it leaves from, when the provider says: "track 4" for rail, "stand F" for buses and boats
    function platformText(d) {
        if (!d?.platform) return "";
        return ["TRAIN", "METRO", "TRAM"].includes(d.mode) ? Language.t("departures.track", { platform: d.platform }) : Language.t("departures.stand", { platform: d.platform });
    }
    // the number on it: the provider's text colour with its own colour, else dark or light by the fill
    function lineInk(it, fill) {
        if (fill.a === 0) return root.accent;
        if (!it.look && lineColors !== "theme" && it.color)
            return it.textColor || (0.2126 * fill.r + 0.7152 * fill.g + 0.0722 * fill.b > 0.55 ? "#1a1a1a" : "#ffffff");
        return Theme.textOnAccent;
    }
    function modeIcon(mode) {
        return ({ BUS: Theme.icon("bus"), TRAM: Theme.icon("tram"), METRO: Theme.icon("metro"), TRAIN: Theme.icon("train"), FERRY: Theme.icon("ferry"), SHIP: Theme.icon("ship"), TAXI: Theme.icon("taxi") })[mode] ?? Theme.icon("tram");
    }

    // ── state ──
    property int page: 0                     // 0 departures, 1 trip (not `tab`: that's the pill's own content in the box)
    property bool stopSearch: false
    onPinnedChanged: if (!pinned) stopSearch = false
    SeenBy { key: "departures"; on: root.seen }     // (its backend fetches the board while one is seen)
    onOpenChanged: {
        Departures.watchers += open ? 1 : -1;
        // (a board fetched a moment ago is shown as it is: Departures.qml, when the board is fetched)
        if (open) { Departures.fetchIfOlder(Departures.openAfter); if (page === 1) Departures.refreshTrip() }
        else if (openChoice) openChoice.choosing = false     // a 🔔 choice doesn't wait for the next opening
    }
    onPageChanged: if (page === 1) Departures.refreshTrip()
    Component.onDestruction: if (open) Departures.watchers -= 1

    readonly property var next: Departures.catchable
    // where the keyboard lands when what it was on went away by the card's doing (a 🔔 opening its
    // choice, the choice closing): ReminderButton sets it; gone with its row (an Item: null then)
    property Item navHint: null
    // the departure (its key) whose 🔔 choice is open: a row made anew (a fetched board) opens it again
    property string choosingKey: ""
    property Item openChoice: null
    property bool choosingByKeys: false
    // Esc (the keyboard on the bar's navigation): an open 🔔 choice closes first, back on its 🔔
    function navBack() {
        if (!openChoice?.choosing) return false;
        openChoice.choosing = false;
        return true;
    }
    readonly property var navFocusHint: navHint && navHint.visible ? navHint : null

    // ───────── keyboard ─────────
    // Avgångar: ↑/↓ departures · ←/→ line · Shift+←/→ direction · Enter 🔔 (←/→ notis/larm, Enter)
    // Resa / stop search: ↑/↓ suggestions or trips · Enter picks · Tab switches tab · Esc backs out
    property int depIndex: 0
    // after picking a stop: show its departures, keyboard on the card (the search field is gone)
    function stopPicked() { stopSearch = false; page = 0; depIndex = 0; root.takeFocus() }
    property int resultIndex: 0
    property int journeyIndex: 0
    Connections { target: Departures; function onResultsChanged() { root.resultIndex = 0 } }
    function clamp(v, lo, hi) { return Math.max(lo, Math.min(hi, v)) }
    function cycle(list, cur, d) { const i = list.indexOf(cur); return list[((i < 0 ? 0 : i) + d + list.length) % list.length] }
    function handleKey(e) {
        const shift = e.modifiers & Qt.ShiftModifier;
        const row = page === 0 ? peek.depListItem.currentItem : peek.journeyListItem.currentItem;
        const picking = row && row.bell && row.bell.choosing;
        if (e.key === Qt.Key_Escape) {
            if (picking) row.bell.choosing = false;
            else if (stopSearch) stopSearch = false;
            else pinned = false;
        } else if (e.key === Qt.Key_Tab || e.key === Qt.Key_Backtab) {
            if (!stopSearch) { page = 1 - page; if (page === 0) root.takeFocus(); else peek.destFieldItem.input.forceActiveFocus() }
        } else if (picking && (e.key === Qt.Key_Left || e.key === Qt.Key_Right)) {
            row.bell.keyMove(e.key === Qt.Key_Left ? -1 : 1);
        } else if (stopSearch || (page === 1 && peek.destFieldItem.text !== "")) {
            const list = stopSearch ? peek.stopResultsItem : peek.destResultsItem;
            if (e.key === Qt.Key_Up || e.key === Qt.Key_Down) {
                resultIndex = clamp(resultIndex + (e.key === Qt.Key_Up ? -1 : 1), 0, list.count - 1);
                list.positionViewAtIndex(resultIndex, ListView.Contain);
            } else return;
        } else if (page === 0 && (e.key === Qt.Key_Up || e.key === Qt.Key_Down)) {
            depIndex = clamp(depIndex + (e.key === Qt.Key_Up ? -1 : 1), 0, peek.depListItem.count - 1);
        } else if (page === 0 && (e.key === Qt.Key_Left || e.key === Qt.Key_Right)) {
            const d = e.key === Qt.Key_Left ? -1 : 1;
            if (shift && Departures.line !== "") Departures.setDirection(cycle([0].concat(Departures.directionsFor(Departures.line).map(x => x.code)), Departures.direction, d));
            else if (!shift) { Departures.setLine(cycle([""].concat(Departures.lines.map(x => x.line)), Departures.line, d)); depIndex = 0 }
        } else if (page === 1 && (e.key === Qt.Key_Up || e.key === Qt.Key_Down)) {
            journeyIndex = clamp(journeyIndex + (e.key === Qt.Key_Up ? -1 : 1), 0, peek.journeyListItem.count - 1);
        } else if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && row && row.bell) {
            row.bell.keyActivate();
            if (row.bell.choosing) root.takeFocus();     // ←/→ go to the picker, not the text field
        } else return;
        e.accepted = true;
    }
    // keybind: opens pinned (keyboard ready) on the focused monitor
    Connections {
        target: Departures
        function onToggleRequested() {
            if (!root.here) return;
            if (root.pinned) root.pinned = false;
            else { root.pin(); root.takeFocus() }
        }
        // a place sent here (the map's or the calendar's "Send to…"): the trip page, open beside the card it came from
        function onTripRequested() {
            if (!root.here) return;
            root.stopSearch = false; root.page = 1;
            if (!root.pinned) root.pinBeside();
        }
    }
    readonly property int pillWidth: pillRow.implicitWidth + Theme.px(20)
    readonly property int cardWidth: Theme.card("M")
    readonly property int cardHeight: Theme.px(470)


    // where a departure row's text starts: after the widest line badge in the list ("12", "IR 35")
    TextMetrics {
        id: lineMetrics
        font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
        text: Departures.mainDepartures.reduce((w, d) => d.line.length > w.length ? d.line : w, "")
    }
    // (the badge's x and width, as Badge has them, then a gap)
    readonly property int rowTextX: Math.max(Theme.px(40), Theme.px(6) + Math.max(Theme.px(22), Math.ceil(lineMetrics.width) + Theme.px(8)) + Theme.px(10))

    // ── small building blocks ──
    component Badge: Rectangle {
        id: badge
        property var item: null                     // a departure, a leg or a line: { line, mode, look, color }
        readonly property string line: item?.line ?? ""
        readonly property color fill: root.lineFill(item)
        width: Math.max(Theme.px(22), Math.ceil(bt.implicitWidth) + Theme.px(8)); height: Theme.px(18); radius: Theme.px(3)
        color: fill
        border.width: fill.a === 0 ? 1 : 0
        border.color: root.accent
        Text {
            id: bt
            anchors.centerIn: parent
            text: badge.line
            color: badge.item ? root.lineInk(badge.item, badge.fill) : root.accent
            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
        }
    }
    component BoardChip: Rectangle {
        id: bc
        property string text
        property bool selected: false
        property bool toggles: true          // false: an action, not a choice (a screen reader doesn't say on/off)
        signal clicked
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Button
        Accessible.name: Accessibility.clean(text)
        Accessible.checkable: toggles
        Accessible.checked: selected
        Accessible.ignored: !visible
        Accessible.onPressAction: bc.clicked()
        width: Math.ceil(bct.implicitWidth) + Theme.px(18); height: Theme.px(24); radius: Theme.px(4)
        color: selected ? Theme.border : bcm.containsMouse ? Theme.bgRaised : "transparent"
        border.width: Theme.px(1); border.color: selected ? Theme.border : Theme.bgHigh
        Text {
            id: bct
            anchors.centerIn: parent
            text: bc.text
            color: bc.selected ? root.amber : root.amberDim
            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: bc.selected
        }
        MouseArea { id: bcm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: bc.clicked() }
    }
    component BoardButton: Rectangle {   // small icon button
        id: bb
        property string icon
        property bool active: false
        property int size: Theme.px(24)
        property string hint                 // what it does, in words (screen readers: the icon says nothing)
        property bool toggleable: false      // on/off: a screen reader says which (`active`)
        signal clicked(var mouse)            // mouse: null from the keyboard (Bar's navUse) or a screen reader
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.Button
        Accessible.name: bb.hint
        Accessible.checkable: bb.toggleable
        Accessible.checked: bb.active
        Accessible.ignored: !visible
        Accessible.onPressAction: bb.clicked(null)
        width: size; height: size; radius: Theme.px(4)
        color: bbm.containsMouse ? root.amberFaint : "transparent"
        Text {
            anchors.centerIn: parent
            text: bb.icon
            color: bb.active ? root.accent : bbm.containsMouse ? root.amber : root.amberDim
            font.family: Theme.font; font.pixelSize: Theme.fs("medium")
        }
        MouseArea { id: bbm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: m => bb.clicked(m ?? null) }
    }
    component BoardField: Rectangle {
        id: bf
        property alias text: bfi.text
        property alias input: bfi
        property string placeholder
        signal edited
        signal accepted
        height: Theme.px(32); radius: Theme.px(4)
        color: Theme.bgRaised
        border.width: Theme.px(1); border.color: bfi.activeFocus ? Theme.accent : Theme.border
        TextInput {
            id: bfi
            Accessible.name: bf.placeholder
            Accessible.ignored: !visible
            x: Theme.px(10); width: parent.width - Theme.px(20)
            anchors.verticalCenter: parent.verticalCenter
            clip: true
            color: root.amber
            selectionColor: root.amberFaint
            font.family: Theme.font; font.pixelSize: Theme.px(14)
            onTextEdited: bf.edited()
            // Enter is handled here only — letting it travel on to the card as well made it
            // act twice (open the 🔔 picker and confirm it in one press)
            Keys.onReturnPressed: e => { bf.accepted(); e.accepted = true }
            Keys.onEnterPressed: e => { bf.accepted(); e.accepted = true }
            onActiveFocusChanged: if (activeFocus) root.pin()
        }
        Text {
            x: Theme.px(10); anchors.verticalCenter: parent.verticalCenter
            visible: bfi.text === "" && !bfi.preeditText
            text: bf.placeholder
            color: root.amberDim
            font.family: Theme.font; font.pixelSize: Theme.px(14)
        }
        // clicking the field pins the card so the keyboard can reach it
        TapHandler { onTapped: { root.pin(); bfi.forceActiveFocus() } }
    }

    // 🔔: pick a notification, or send the trip as an event to whoever takes one (the bar says who:
    // the clock's alarm, the calendar …; several in a row, it stays open while you pick; closes itself
    // after 6 s); set → shows which, click removes it from all of them
    component ReminderButton: Row {
        id: rb
        property string key
        property real depart
        property string label
        property bool choosing: false
        property int chooseIndex: 0          // keyboard: 0 notify, then the receivers
        // the keyboard (Super+B): Enter on 🔔 hides it for the choice, Enter on a choice closes the
        // choice: it lands on the first choice, then back on 🔔 (navFocusHint), not the card's top
        onChoosingChanged: {
            root.navHint = choosing ? notifyChip : bellButton;
            if (choosing) { root.choosingKey = key; root.openChoice = rb }
            else {
                if (root.choosingKey === key) root.choosingKey = "";
                if (root.openChoice === rb) root.openChoice = null;
                chooseTimeout.stop();
            }
        }
        // made anew while its choice was open (the board fetched): open again, the keyboard on it
        Component.onCompleted: if (key !== "" && root.choosingKey === key) { byKeys = root.choosingByKeys; choosing = true; hold() }
        // opened by the keyboard or a screen reader: open until Enter or Esc (no one should be timed);
        // by the mouse: 6 s by the clock (Qt's Timer can stall and then catch up in a burst: a 6 s one
        // fired after 2 s; the time left is checked against Date.now)
        property bool byKeys: false
        onByKeysChanged: if (choosing) root.choosingByKeys = byKeys
        property real chooseSince: 0
        function hold() {
            chooseSince = Date.now();
            root.choosingByKeys = byKeys;
            if (byKeys) chooseTimeout.stop();
            else { chooseTimeout.interval = 6000; chooseTimeout.restart() }
        }
        readonly property var targets: Share.targets("text/calendar", "departures.trip", "departures")
        readonly property var current: { Departures.reminders; return Departures.reminderFor(key) }
        readonly property bool active: current !== null
        readonly property var sentTo: current?.type === "sent" ? current.receipts.map(x => x.to) : []
        function send(to) {
            const parcel = Departures.reminderEvent(key, depart, label);
            Departures.addSent(key, depart, label, parcel, Share.send(parcel, to));
            hold();
        }
        // keyboard: Enter = open the picker / take the highlighted choice / remove a set reminder
        function keyActivate() {
            if (choosing && chooseIndex === 0) { Departures.addReminder(key, depart, label); choosing = false }
            else if (choosing) send(targets[chooseIndex - 1].id);
            else if (active) Departures.removeReminder(key);
            else { byKeys = true; choosing = true; chooseIndex = 0; hold() }
        }
        function keyMove(d) { chooseIndex = Math.max(0, Math.min(targets.length, chooseIndex + d)); hold() }
        spacing: Theme.space(1)
        BoardChip {
            id: notifyChip
            toggles: false      // an action: a screen reader doesn't say on/off
            visible: rb.choosing
            selected: rb.chooseIndex === 0
            text: Theme.icon("notify") + " " + Language.t("departures.notify")
            onClicked: { Departures.addReminder(rb.key, rb.depart, rb.label); rb.choosing = false }
        }
        Repeater {
            model: rb.choosing ? rb.targets : []
            BoardChip {
                required property var modelData
                required property int index
                visible: rb.choosing
                toggles: true       // on once sent there
                selected: rb.chooseIndex === index + 1 || rb.sentTo.includes(modelData.id)
                text: (modelData.icon ? Theme.icon(modelData.icon) + " " : "") + modelData.label
                onClicked: if (!rb.sentTo.includes(modelData.id)) rb.send(modelData.id)
            }
        }
        BoardButton {
            id: bellButton
            visible: !rb.choosing
            active: rb.active
            icon: rb.current?.type === "sent" ? Theme.icon(Departures.sentIcon(rb.current) || "notify") : rb.active ? Theme.icon("notify") : Theme.icon("notifyOff")
            hint: (rb.active ? Language.t("departures.remove_the_reminder") : Language.t("departures.remind_me")) + ": " + rb.label + ", " + DateTime.time(rb.depart, root.dateTime)   // which one
            onClicked: m => {
                if (rb.active) Departures.removeReminder(rb.key);
                else { rb.byKeys = !m; rb.choosing = true; rb.hold() }
            }
        }
        Timer {
            id: chooseTimeout
            interval: 6000
            onTriggered: {
                const left = 6000 - (Date.now() - rb.chooseSince);
                if (left > 50) { interval = left; restart() } else rb.choosing = false;
            }
        }
    }
    // HH:MM you scroll: hours ±1 h, minutes ±5 min
    component BoardTime: Rectangle {
        id: bt2
        property int minutes: 0
        signal nudged(int delta)
        width: btr.implicitWidth + Theme.px(14); height: Theme.px(24); radius: Theme.px(4)
        color: Theme.bgRaised
        border.width: Theme.px(1); border.color: Theme.border
        Row {
            id: btr
            anchors.centerIn: parent
            Text {
                text: Language.pad(Math.floor(bt2.minutes / 60))
                color: bhW.containsMouse ? Theme.accent : root.accent
                font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
                WheelArea { id: bhW; anchors.fill: parent; hoverEnabled: true; onStep: dir => bt2.nudged(dir * 60) }
            }
            Text { text: ":"; color: root.accent; font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true }
            Text {
                text: Language.pad(bt2.minutes % 60)
                color: bmW.containsMouse ? Theme.accent : root.accent
                font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
                WheelArea { id: bmW; anchors.fill: parent; hoverEnabled: true; onStep: dir => bt2.nudged(dir * 5) }
            }
        }
    }

    // ───────── the pill (CardPill in a PillBox) ─────────
    tabInset: Theme.px(10)
    tabWidth: root.pillWidth
    peekWidth: root.cardWidth
    peekHeight: root.cardHeight
    tabColor: root.board
    cardColor: root.board
    onKeyPressed: e => root.handleKey(e)   // Esc: the bell picker, then the stop search, then the card

    tab: TabRow {
        id: pillRow
        spacing: Theme.space(1.5)
        Badge {
            visible: root.next !== null
            anchors.verticalCenter: parent.verticalCenter
            item: root.next
        }
        Glyph {   // compact (a narrow bar): the line and the minutes, without where it goes
            visible: !root.compact || root.next === null
            anchors.verticalCenter: parent.verticalCenter
            text: root.next ? root.next.destination
                : !Departures.hasStop ? Language.t("departures.choose_a_stop")
                : Departures.error && !Departures.fetched ? Departures.providerName + " –"
                : Departures.fetched ? Language.t("departures.no_more_departures") : Departures.providerName + " …"
            color: root.next ? root.amber : root.amberDim
            font.family: Theme.font; font.pixelSize: Theme.fontSize; font.bold: true
        }
        Glyph {
            visible: root.next !== null
            anchors.verticalCenter: parent.verticalCenter
            text: root.next ? Departures.countdown(root.next.expected) : ""
            color: root.accent
        }
        // leave in … (walking time)
        Glyph {
            id: leaveText
            visible: root.next !== null && Departures.walk > 0
            anchors.verticalCenter: parent.verticalCenter
            readonly property real leaveIn: root.next ? (Departures.leaveAt(root.next.expected) - Departures.now) / 60000 : 99
            text: Theme.icon("walk") + " " + (leaveIn < 1 ? Language.t("departures.go") : Language.t("departures.min_short", { count: Math.floor(leaveIn) }))
            color: leaveIn < 1 ? root.alert : leaveIn < 3 ? root.accent : root.amberDim
            font.family: Theme.font; font.pixelSize: Theme.fontSize; font.bold: leaveIn < 1
        }
        Glyph {   // stale / disruption marker
            visible: Departures.stale || Departures.stopDeviations.length > 0 || (root.next?.deviations?.length ?? 0) > 0
            anchors.verticalCenter: parent.verticalCenter
            text: Theme.icon("warning")
            color: root.alert
            font.family: Theme.font; font.pixelSize: Theme.fs("body")
        }
    }

    peekView: Component { Item {
        readonly property Item depListItem: depList     // (the pill reaches it)
        readonly property Item journeyListItem: journeyList     // (the pill reaches it)
        readonly property Item destFieldItem: destField     // (the pill reaches it)
        readonly property Item destResultsItem: destResults     // (the pill reaches it)
        readonly property Item stopResultsItem: stopResults     // (the pill reaches it)
        width: root.cardWidth; height: root.cardHeight
        // the keyboard (elements/CardNavigation.js): placed by hand, top to bottom: the tabs, the stop and its
        // buttons, the page (departures, a trip, or the stop search), whose data it is
        readonly property string cardLayout: "list"
        // Departures | Trip, beside the box's tabs
        CardHeaderRow {
            pill: root; atStart: true
            BoardChip { text: Language.t("departures.departures"); selected: root.page === 0; onClicked: root.page = 0 }
            BoardChip { text: Language.t("departures.trip"); selected: root.page === 1; onClicked: { root.page = 1; root.pin() } }
        }

        Item {   // the stop: its name, then its buttons (placed by hand: the wrapper changes nothing on screen)
            readonly property string cardLayout: "row"
            width: parent.width; height: parent.height
            // stop name + change stop + status
            Text {
                id: stopTitle
                readonly property bool navStop: true     // the stop, for the keyboard and screen readers
                readonly property bool a11ySpeaks: true
                Accessible.role: Accessible.StaticText
                Accessible.name: Departures.hasStop ? Language.t("departures.stop", { stop_name: Departures.stopName }) : Language.t("departures.choose_a_stop")
                Accessible.ignored: !visible
                x: Theme.px(16); y: Theme.px(40)
                width: Math.min(implicitWidth, Theme.px(260))
                elide: Text.ElideRight
                text: Departures.stopName || Language.t("departures.choose_a_stop")
                color: Departures.hasStop ? root.amber : root.amberDim
                font.family: Theme.font; font.pixelSize: Theme.px(19); font.bold: true
            }
            BoardButton {   // ⌂: lit at your home stop; elsewhere a click makes this stop your home stop
                id: homeButton
                x: stopTitle.x + stopTitle.width + Theme.px(6); y: Theme.px(41)
                visible: Departures.hasStop
                icon: Theme.icon("home")
                active: Departures.atHome
                hint: Departures.atHome ? Language.t("departures.your_home_stop") : Language.t("departures.make_this_your_home_stop")
                onClicked: if (!Departures.atHome) Departures.setHome()
            }
            BoardButton {
                id: findButton
                x: (homeButton.visible ? homeButton.x + homeButton.width : stopTitle.x + stopTitle.width) + Theme.px(6); y: Theme.px(41)
                icon: Theme.icon("find")
                active: root.stopSearch
                hint: Language.t("departures.find_a_stop"); toggleable: true
                onClicked: { root.pin(); root.stopSearch = !root.stopSearch; if (root.stopSearch) { stopField.text = ""; Departures.results = []; stopField.input.forceActiveFocus() } }
            }
            BoardButton {   // the lines, directions and walk time: shown or folded away (more room for the departures)
                id: foldButton
                x: findButton.x + findButton.width + Theme.px(6); y: Theme.px(41)
                visible: root.page === 0 && !root.stopSearch && Departures.hasStop
                icon: Theme.icon("filter")
                active: !Departures.optionsHidden       // lit while they show (as the music pill's queue)
                toggleable: true
                hint: Language.t("departures.lines_and_walk_time")
                onClicked: Departures.setOptionsHidden(!Departures.optionsHidden)
            }
            BoardButton {   // ↻: the board now (else it's fetched only when needed: Departures.qml)
                x: updatedText.x - width - Theme.px(4); y: Theme.px(41)
                visible: updatedText.visible && root.page === 0 && !root.stopSearch
                icon: Theme.icon("refresh")
                hint: Language.t("departures.fetch_now")
                onClicked: Departures.refresh()
            }
            Text {
                id: updatedText
                anchors.right: parent.right; anchors.rightMargin: Theme.space(4)
                y: Theme.px(46)
                visible: Departures.hasStop && !Departures.needsContact
                text: Departures.error && Departures.fetched ? Language.t("departures.offline", { time: DateTime.time(Departures.fetched, root.dateTime) })
                    : Departures.fetched ? Language.t("departures.updated", { time: DateTime.time(Departures.fetched, root.dateTime) }) : Departures.error ? Language.t("departures.no_connection") : "…"
                color: Departures.error || Departures.stale ? root.alert : root.amberDim
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
        }
        Rectangle { x: Theme.px(14); y: Theme.px(74); width: parent.width - Theme.px(28); height: Theme.px(1); color: root.rule }

        // ═════ Departures ═════
        Item {
            visible: root.page === 0 && !root.stopSearch
            y: Theme.px(82); width: parent.width; height: parent.height - y - Theme.px(16)
            readonly property string cardLayout: "list"     // the lines and the walk time, the directions, the departures

            Item {   // the lines, then the walk time beside them (the wrapper changes nothing on screen)
                readonly property string cardLayout: "row"
                visible: !Departures.optionsHidden
                width: parent.width; height: parent.height
                // lines at the stop (Alla + each line), then the chosen line's directions
                CardFlow {
                    id: lineFlow
                    x: Theme.px(14)
                    width: parent.width - Theme.px(28) - walkRow.width - Theme.px(10)
                    spacing: Theme.space(1)
                    BoardChip { text: Language.t("departures.all"); selected: Departures.line === ""; onClicked: { Departures.setLine(""); root.depIndex = 0 } }
                    Repeater {
                        model: Departures.lines
                        delegate: BoardChip {
                            required property var modelData
                            text: modelData.line
                            selected: Departures.line === modelData.line
                            onClicked: { Departures.setLine(modelData.line); root.depIndex = 0 }
                            Rectangle {   // the line's colour as a small bar under the number
                                anchors.bottom: parent.bottom; anchors.bottomMargin: Theme.space(0.5)
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: parent.width - Theme.px(12); height: Theme.px(2); radius: Theme.px(1)
                                readonly property color lc: root.lineFill(modelData)
                                color: lc.a > 0 ? lc : root.accent
                                opacity: parent.selected ? 1 : 0.5
                            }
                        }
                    }
                }
                CardRow {
                    id: walkRow
                    anchors.right: parent.right; anchors.rightMargin: Theme.space(3)
                    spacing: Theme.space(0.5)
                    BoardButton { icon: Theme.icon("minus"); hint: Language.t("departures.walk_to_the_stop_minutes", { count: Departures.walk }) + ", " + Language.t("departures.less"); onClicked: Departures.setWalk(Departures.walk - 1) }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: Theme.icon("walk") + " " + Language.t("departures.min_short", { count: Departures.walk })
                        color: root.amber
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                        WheelArea { anchors.fill: parent; onStep: dir => Departures.setWalk(Departures.walk + dir) }
                    }
                    BoardButton { icon: Theme.icon("plus"); hint: Language.t("departures.walk_to_the_stop_minutes", { count: Departures.walk }) + ", " + Language.t("departures.more"); onClicked: Departures.setWalk(Departures.walk + 1) }
                }
            }
            CardRow {
                id: dirRow
                readonly property var dirs: Departures.directionsFor(Departures.line)
                visible: !Departures.optionsHidden && Departures.line !== "" && dirs.length > 1
                x: Theme.px(14); y: lineFlow.y + lineFlow.height + Theme.px(6)
                spacing: Theme.space(1)
                BoardChip { text: "↔ " + Language.t("departures.both"); selected: Departures.direction === 0; onClicked: Departures.setDirection(0) }
                Repeater {
                    model: dirRow.dirs
                    delegate: BoardChip {
                        required property var modelData
                        text: "→ " + modelData.name
                        selected: Departures.direction === modelData.code
                        onClicked: Departures.setDirection(modelData.code)
                    }
                }
            }
            // disruptions at the stop
            Rectangle {
                id: banner
                visible: Departures.stopDeviations.length > 0
                x: Theme.px(14); y: Departures.optionsHidden ? 0 : (dirRow.visible ? dirRow.y + dirRow.height : lineFlow.y + lineFlow.height) + Theme.px(6)
                width: parent.width - Theme.px(28)
                height: visible ? bannerText.implicitHeight + Theme.px(12) : 0
                radius: Theme.px(4)
                color: Qt.alpha(Theme.error, 0.12)
                Text {
                    id: bannerText
                    x: Theme.px(8); y: Theme.px(6); width: parent.width - Theme.px(16)
                    wrapMode: Text.WordWrap
                    maximumLineCount: 3
                    elide: Text.ElideRight
                    text: Theme.icon("warning") + "  " + Departures.stopDeviations.join("  ·  ")
                    color: root.alert
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }

            Rectangle {
                id: listRule
                visible: !Departures.optionsHidden || banner.visible
                x: Theme.px(14); y: banner.visible ? banner.y + banner.height + Theme.px(6) : banner.y
                width: parent.width - Theme.px(28); height: Theme.px(1); color: root.rule
            }
            ListView {
                id: depList
                readonly property string cardLayout: "list"
                readonly property bool announcePosition: true
                cacheBuffer: 100000     // (as journeyList: all the rows, for the keyboard)
                x: Theme.px(8)
                // under the options and the notices, a line between (none when both are folded away)
                y: listRule.visible ? listRule.y + Theme.px(7) : 0
                currentIndex: root.depIndex
                onCountChanged: root.depIndex = root.clamp(root.depIndex, 0, Math.max(0, count - 1))
                highlightMoveDuration: 120
                highlight: Rectangle { radius: Theme.px(6); color: Theme.bgRaised; visible: root.pinned }
                width: parent.width - Theme.px(16)
                height: parent.height - y - Theme.px(10)
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                // a ScriptModel keeps the rows that stay: a plain list is a new model at every tick of
                // Departures.now (its filter), and each row was made anew: an open 🔔 choice closed and
                // the keyboard fell to the card's top (tests/depbell_test.sh)
                model: ScriptModel { values: Departures.mainDepartures }
                delegate: Item {
                    id: drow
                    required property var modelData
                    required property int index
                    readonly property alias bell: bell
                    readonly property var dep: modelData
                    HoverHandler { onHoveredChanged: if (hovered) root.depIndex = drow.index }
                    readonly property string key: Departures.depKey(dep)
                    readonly property bool makeable: !dep.cancelled && dep.expected - Departures.now >= Departures.walk * 60000 - 30000
                    width: depList.width
                    height: dep.deviations.length ? Theme.px(58) : Theme.px(44)
                    // the keyboard stops on it, a screen reader says it in full
                    readonly property bool navStop: true
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.ListItem
                    Accessible.name: { Departures.now; return root.depSpoken(drow.dep, true) }
                    Accessible.ignored: !visible

                    Rectangle { anchors.bottom: parent.bottom; x: Theme.px(6); width: parent.width - Theme.px(12); height: Theme.px(1); color: root.rule }
                    Badge { x: Theme.px(6); y: Theme.px(8); item: drow.dep }
                    Text {
                        x: root.rowTextX; y: Theme.px(6)
                        width: parent.width - x - Theme.px(120)
                        elide: Text.ElideRight
                        text: drow.dep.destination
                        color: drow.makeable ? root.amber : root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.px(15); font.bold: true
                        font.strikeout: drow.dep.cancelled
                    }
                    Text {   // scheduled time, delay / cancelled
                        x: root.rowTextX; y: Theme.px(25)
                        text: drow.dep.cancelled ? Language.t("departures.cancelled")
                            : DateTime.time(drow.dep.scheduled, root.dateTime) + (drow.dep.delay > 0 ? "  +" + Language.t("departures.min_short", { count: drow.dep.delay }) : drow.dep.delay < 0 ? "  " + Language.t("departures.min_short", { count: drow.dep.delay }) : "")
                              + (drow.dep.platform ? "  ·  " + root.platformText(drow.dep) : "")
                        color: drow.dep.cancelled || drow.dep.delay > 1 ? root.alert : root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    Text {   // disruption on this departure
                        visible: drow.dep.deviations.length > 0
                        x: root.rowTextX; y: Theme.px(40)
                        width: parent.width - x - Theme.px(12)
                        elide: Text.ElideRight
                        text: Theme.icon("warning") + " " + drow.dep.deviations.join(" · ")
                        color: root.alert
                        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                    Text {   // countdown
                        visible: !bell.choosing       // make room for the notis/alarm picker
                        anchors.right: bell.left; anchors.rightMargin: Theme.space(2)
                        y: Theme.px(8)
                        text: drow.dep.cancelled ? "–" : Departures.countdown(drow.dep.expected)
                        color: drow.makeable ? root.accent : root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                    }
                    ReminderButton {   // remind me when it's time to leave: notification or alarm
                        id: bell
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                        y: Theme.px(6)
                        visible: drow.makeable || active
                        key: drow.key
                        depart: drow.dep.expected
                        label: Language.t("departures.towards", { line: drow.dep.line, destination: drow.dep.destination })
                    }
                }
                Text {
                    visible: depList.count === 0
                    anchors.centerIn: parent
                    width: parent.width - Theme.px(60)
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: Departures.needsContact ? Language.t("departures.is_off_it_asks_every_app", { provider_name: Departures.providerName })
                        : !Departures.hasStop ? Language.t("departures.choose_a_stop")
                        : Departures.error && !Departures.fetched ? Language.t("departures.no_contact_with", { provider_name: Departures.providerName })
                        : Departures.fetched ? Language.t("departures.no_more_departures_2") : Language.t("departures.loading")
                    color: root.amberDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                }
            }
        }

        // ═════ Trip ═════
        Item {
            visible: root.page === 1 && !root.stopSearch
            y: Theme.px(82); width: parent.width; height: parent.height - y - Theme.px(16)
            readonly property string cardLayout: "list"     // where to, recent places (or what the search found), when, the trips

            BoardField {
                id: destField
                x: Theme.px(14); width: parent.width - Theme.px(28)
                placeholder: Language.t("departures.to_search_stop")
                onEdited: Departures.search(text)
                onAccepted: {
                    if (text !== "" && Departures.results.length) {
                        Departures.planTrip(Departures.results[root.clamp(root.resultIndex, 0, Departures.results.length - 1)]);
                        text = ""; Departures.results = []; root.journeyIndex = 0;
                    } else if (text === "" && journeyList.currentItem) {
                        journeyList.currentItem.bell.keyActivate();     // Enter on a trip = 🔔
                        if (journeyList.currentItem.bell.choosing) root.takeFocus();
                    }
                }
            }
            // recent destinations
            CardFlow {
                id: recentRow
                visible: destField.text === ""
                x: Theme.px(14); y: Theme.px(40); width: parent.width - Theme.px(28)
                spacing: Theme.space(1)
                Repeater {
                    model: Departures.recent
                    delegate: BoardChip {
                        required property var modelData
                        text: modelData.name
                        selected: Departures.tripDest?.tripId === modelData.tripId
                        onClicked: Departures.planTrip(modelData)
                        readonly property Item navUseGoesTo: journeyList   // Enter: on to its first trip
                    }
                }
            }
            // search results
            ListView {
                id: destResults
                readonly property string cardLayout: "list"
                visible: destField.text !== ""
                x: Theme.px(14); y: Theme.px(40); width: parent.width - Theme.px(28)
                height: Math.min(contentHeight, parent.height - y - Theme.px(10))
                clip: true
                model: Departures.results
                delegate: Rectangle {
                    required property var modelData
                    required property int index
                    width: destResults.width; height: Theme.px(32); radius: Theme.px(4)
                    color: index === root.resultIndex ? Theme.bgHigh : rm.containsMouse ? root.amberFaint : "transparent"
                    Text {
                        x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        text: modelData.name + "  "
                        color: root.amber
                        font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                    }
                    Text {
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                        anchors.verticalCenter: parent.verticalCenter
                        text: modelData.locality + "  " + modelData.modes.map(m => root.modeIcon(m)).join(" ")
                        color: root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    MouseArea {
                        id: rm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        onClicked: { Departures.planTrip(modelData); destField.text = ""; Departures.results = [] }
                    }
                }
            }

            // when: now / leave at / arrive by
            CardRow {
                id: timeRow
                visible: destField.text === ""
                x: Theme.px(14); y: recentRow.y + recentRow.height + (Departures.recent.length ? Theme.px(10) : 0)
                spacing: Theme.space(1.5)
                BoardChip { text: Language.t("departures.now"); selected: Departures.tripMode === "now"; onClicked: Departures.setTripMode("now") }
                BoardChip { text: Language.t("departures.leave_2"); selected: Departures.tripMode === "dep"; onClicked: Departures.setTripMode("dep") }
                BoardChip { text: Language.t("departures.arrive"); selected: Departures.tripMode === "arr"; onClicked: Departures.setTripMode("arr") }
                Item { width: Theme.px(6); height: Theme.px(1); visible: Departures.tripMode !== "now" }
                BoardChip {
                    toggles: false      // an action: a screen reader doesn't say on/off
                    visible: Departures.tripMode !== "now"
                    text: Departures.tripDay === 0 ? Language.t("departures.today") : Language.t("departures.tomorrow")
                    selected: true
                    onClicked: Departures.setTripDay(1 - Departures.tripDay)
                }
                BoardTime {
                    visible: Departures.tripMode !== "now"
                    minutes: Departures.tripMinutes
                    onNudged: delta => Departures.shiftTripTime(delta)
                }
            }

            // journeys
            Text {
                visible: destField.text === "" && Departures.tripDest !== null
                x: Theme.px(16); y: timeRow.y + Theme.px(36)
                width: parent.width - Theme.px(32)
                elide: Text.ElideRight
                text: Departures.stopName + "  →  " + (Departures.tripDest?.name ?? "")
                      + (Departures.tripMode === "now" ? "" : "  ·  " + Language.t(Departures.tripMode === "dep" ? "departures.leave_at" : "departures.arrive_by", { time: DateTime.time(Departures.tripTarget, root.dateTime) })
                         + (Departures.tripDay ? " " + Language.t("departures.tomorrow") : ""))
                color: root.amberDim
                font.family: Theme.font; font.pixelSize: Theme.fs("body")
            }
            ListView {
                id: journeyList
                readonly property string cardLayout: "list"
                readonly property bool announcePosition: true
                cacheBuffer: 100000     // every row made, not only those in view: the keyboard reaches them all (a few)
                visible: destField.text === ""
                x: Theme.px(8); y: timeRow.y + Theme.px(56)
                width: parent.width - Theme.px(16)
                height: parent.height - y - Theme.px(10)
                clip: true
                model: ScriptModel { values: Departures.journeys.filter(j => j.dep > Departures.now - 30000) }   // (as the board's)
                currentIndex: root.journeyIndex
                onCountChanged: root.journeyIndex = root.clamp(root.journeyIndex, 0, Math.max(0, count - 1))
                highlightMoveDuration: 120
                highlight: Rectangle { radius: Theme.px(6); color: Theme.bgRaised; visible: root.pinned }
                delegate: Item {
                    id: jrow
                    required property var modelData
                    required property int index
                    readonly property alias bell: jbell
                    HoverHandler { onHoveredChanged: if (hovered) root.journeyIndex = jrow.index }
                    readonly property var j: modelData
                    readonly property string key: "trip|" + (Departures.tripDest?.tripId ?? "") + "|" + j.dep
                    readonly property real leaveIn: (Departures.leaveAt(j.dep) - Departures.now) / 60000
                    width: journeyList.width; height: Theme.px(66)
                    // the keyboard stops on it, a screen reader says it in full
                    readonly property bool navStop: true
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.ListItem
                    Accessible.name: { Departures.now; return root.tripSpoken(jrow.j) }
                    Accessible.ignored: !visible
                    Rectangle { anchors.bottom: parent.bottom; x: Theme.px(6); width: parent.width - Theme.px(12); height: Theme.px(1); color: root.rule }
                    Text {
                        x: Theme.px(8); y: Theme.px(6)
                        text: DateTime.time(jrow.j.dep, root.dateTime) + "  →  " + DateTime.time(jrow.j.arr, root.dateTime)
                        color: root.accent
                        font.family: Theme.font; font.pixelSize: Theme.px(17); font.bold: true
                    }
                    Text {
                        anchors.right: jmap.visible ? jmap.left : jbell.left; anchors.rightMargin: Theme.space(2)
                        y: Theme.px(9)
                        visible: !jbell.choosing      // make room for the notis/alarm picker
                        text: (jrow.j.best ? Theme.icon("best") + " " + Language.t("departures.best") + "  ·  " : "") + Language.t("departures.min_short", { count: jrow.j.duration }) + " · " + root.changesText(jrow.j.changes)
                        color: jrow.j.best ? root.accent : root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                    }
                    Row {   // legs: badges with › between, walking as 🚶
                        x: Theme.px(8); y: Theme.px(36)
                        spacing: Theme.space(1)
                        Repeater {
                            model: jrow.j.legs.filter(l => !l.walk || l.dep !== l.arr)
                            delegate: Row {
                                required property var modelData
                                required property int index
                                spacing: Theme.space(1)
                                Text {
                                    visible: index > 0
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: "›"; color: root.amberDim
                                    font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                                }
                                Text {
                                    visible: modelData.walk
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: Theme.icon("walk"); color: root.amberDim
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                }
                                Badge { visible: !modelData.walk; item: modelData }
                            }
                        }
                    }
                    Text {
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                        y: Theme.px(38)
                        text: jrow.leaveIn < -1 ? Language.t("departures.won_t_make_it") : jrow.leaveIn < 1 ? Language.t("departures.go_now")
                            : jrow.leaveIn > 60 ? Language.t("departures.leave", { time: DateTime.time(Departures.leaveAt(jrow.j.dep), root.dateTime) })
                            : Language.t("departures.leave_in_min", { leave_in: Math.floor(jrow.leaveIn) })
                        color: jrow.leaveIn < -1 ? root.amberDim : jrow.leaveIn < 1 ? root.alert : root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    BoardButton {   // the trip shown (GPX through Share.show: the pill that shows trips, the map)
                        id: jmap
                        anchors.right: jbell.left; anchors.rightMargin: Theme.space(0.5)
                        y: Theme.px(4)
                        visible: !jbell.choosing && Share.showers("application/gpx+xml").length > 0 && jrow.j.legs.some(l => (l.shape ?? []).length > 1)
                        icon: Theme.icon("map")
                        hint: Language.t("departures.show_the_trip_on_the_map")
                        onClicked: Share.show(Departures.tripParcel(jrow.j))
                    }
                    ReminderButton {
                        id: jbell
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                        y: Theme.px(4)
                        key: jrow.key
                        depart: jrow.j.dep
                        label: Language.t("departures.trip_to", { trip_dest: Departures.tripDest?.name ?? "" })
                    }
                }
                Text {
                    visible: journeyList.count === 0
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: Theme.px(20)
                    text: Departures.tripLoading ? Language.t("departures.searching_trips") : Departures.tripError ? Departures.tripError
                        : Departures.tripDest ? "" : Language.t("departures.search_for_a_stop_to_travel")
                    color: root.amberDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                }
            }
        }

        // ═════ change stop ═════
        Item {
            id: stopPanel
            visible: root.stopSearch
            readonly property string cardLayout: "list"     // the search, then the stops it found
            // the list: your home stop first while nothing's typed (when you're elsewhere)
            readonly property var stopChoices: (stopField.text.length < 2 && Departures.home && !Departures.atHome
                ? [{ home: true, id: String(Departures.home.id), tripId: String(Departures.home.tripId ?? Departures.home.id),
                     name: Departures.home.name ?? "", locality: "", modes: [] }] : []).concat(Departures.results.filter(r => r.id))
            y: Theme.px(82); width: parent.width; height: parent.height - y - Theme.px(16)
            BoardField {
                id: stopField
                x: Theme.px(14); width: parent.width - Theme.px(28)
                placeholder: Language.t("departures.change_stop_search")
                onEdited: Departures.search(text)
                onAccepted: {
                    const list = stopPanel.stopChoices;
                    if (list.length) { Departures.setStop(list[root.clamp(root.resultIndex, 0, list.length - 1)]); root.stopPicked() }
                }
            }
            ListView {
                id: stopResults
                readonly property string cardLayout: "list"
                x: Theme.px(14); y: Theme.px(40); width: parent.width - Theme.px(28)
                height: parent.height - y - Theme.px(10)
                clip: true
                model: stopPanel.stopChoices
                delegate: Rectangle {
                    required property var modelData
                    required property int index
                    width: stopResults.width; height: Theme.px(34); radius: Theme.px(4)
                    color: index === root.resultIndex ? Theme.bgHigh : sm.containsMouse ? root.amberFaint : "transparent"
                    Text {
                        x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        text: (modelData.home ? Theme.icon("home") + "  " : "") + modelData.name
                        color: root.amber
                        font.family: Theme.font; font.pixelSize: Theme.px(14)
                    }
                    Text {
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                        anchors.verticalCenter: parent.verticalCenter
                        text: modelData.home ? Language.t("departures.your_home_stop_2") : modelData.locality + "  " + modelData.modes.map(m => root.modeIcon(m)).join(" ")
                        color: root.amberDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    MouseArea {
                        id: sm; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                        onClicked: { Departures.setStop(modelData); root.stopPicked() }
                    }
                }
                Text {
                    visible: stopResults.count === 0
                    x: Theme.px(4); y: Theme.px(8)
                    text: Departures.searching ? Language.t("departures.searching") : stopField.text.length >= 2 ? Language.t("departures.no_matches") : Language.t("departures.type_at_least_two_letters")
                    color: root.amberDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
            }
        }
        // whose data this is, as the provider's terms ask; a click opens their page
        CardRow {
            x: Theme.px(16); y: parent.height - Theme.px(20)
            spacing: Theme.space(3)
            Repeater {
                model: Departures.credits
                delegate: Text {
                    required property var modelData
                    text: modelData.text
                    color: creditMouse.containsMouse ? root.accent : root.amberDim
                    font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    MouseArea {
                        id: creditMouse
                        anchors.fill: parent
                        enabled: !!modelData.url
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: Qt.openUrlExternally(modelData.url)
                    }
                }
            }
        }
    } }
}
