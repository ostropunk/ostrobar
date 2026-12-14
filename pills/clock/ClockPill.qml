import QtQuick
import Quickshell
import Quickshell.Hyprland
import qs.elements
import qs.pills.clock


// The time in the clock box, as a pill for any PillBox: click = countdown timer and alarms
// (Countdown.qml, Alarm.qml) in a panel under the bar, centred under the box. Hovering does nothing.
// The pill shows a running timer and the next alarm; while one rings, a click silences it, and it
// opens by itself on the focused monitor (Ringer.qml).
// Keys: Tab timer/alarm · Space/Enter start/stop (add the alarm) · ↑/↓ adjust · Esc close
CardPill {
    id: root
    accessibleName: Language.t("clock.clock")      // for screen readers
    SystemClock { id: clock; precision: SystemClock.Minutes }

    fullStyle: "panel"; panelAlign: "box"
    // settings: defaults in ClockConfig.json, your own in config.json
    property bool ringElsewhere: true       // (Alarm.qml reads it: Config.settingsOf)
    property int clockTab: 0            // 0 timer, 1 alarm
    // time picker for a new alarm
    property int newHour: 7
    property int newMinute: 0
    property bool newDaily: false
    function adjustNewAlarm(mins) {
        const t = ((newHour * 60 + newMinute + mins) % 1440 + 1440) % 1440;
        newHour = Math.floor(t / 60); newMinute = t % 60;
    }
    // the layers were laid out in this (with the box once inside the card: `shift`)
    readonly property var size: clockTab === 1 ? [Theme.card("S"), Theme.px(480)] : [Theme.card("S"), Theme.px(282)]
    readonly property int shift: Theme.px(20)
    fullWidth: size[0]; fullHeight: size[1] - shift
    onModeChanged: if (mode === 2 && Alarm.ringing) clockTab = 1

    tabInset: Theme.px(8)      // the same room on both sides (the calendar beside it too)
    tabWidth: Math.ceil(timeRow.implicitWidth) + Theme.px(16)

    tab: TabRow {
        id: timeRow
        y: Math.round((parent.height - height) / 2)
        spacing: Theme.space(2)
        Glyph {
            text: Theme.icon("clock") + " " + DateTime.time(clock.date, root.dateTime)
            steadyDigits: true      // (the pills beside it stay put as the minutes go by)
            color: root.tabHovered || root.mode === 2 ? Theme.accent : Theme.text
            Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
        }
        Glyph {   // live countdown in the pill
            id: pillTimer
            visible: Countdown.active
            steadyDigits: true      // (every second)
            // ringing, paused or running: each its own sign too, not only its colour
            text: (Countdown.finished ? Theme.icon("alarm") : Countdown.paused ? Theme.icon("pause") : Theme.icon("timer")) + " " + DateTime.clock(Countdown.remaining, true)
            color: Countdown.finished ? Theme.error : Countdown.running ? Theme.success : Theme.warning
            SequentialAnimation on opacity {   // blink while ringing
                running: Countdown.finished && !Theme.reduceMotion
                loops: Animation.Infinite
                NumberAnimation { to: 0.25; duration: Theme.ms(450) }
                NumberAnimation { to: 1; duration: Theme.ms(450) }
                onRunningChanged: if (!running) pillTimer.opacity = 1
            }
        }
        Glyph {   // alarm set / snoozed / ringing
            id: pillAlarm
            visible: Alarm.next !== null || Alarm.ringing
            steadyDigits: true
            // snoozed: the snooze sign, not only its colour
            text: (!Alarm.ringing && Alarm.next && Alarm.next.snoozeUntil > 0 ? Theme.icon("snooze") : Theme.icon("alarm")) + " "
                  + (Alarm.ringing ? Alarm.shownTime(Alarm.ringingAlarm, root.dateTime)
                  : Alarm.next ? DateTime.time(Alarm.dueOf(Alarm.next), root.dateTime) : "")
            color: Alarm.ringing ? Theme.error : Alarm.next && Alarm.next.snoozeUntil > 0 ? Theme.warning : Theme.textDim
            SequentialAnimation on opacity {
                running: Alarm.ringing && !Theme.reduceMotion
                loops: Animation.Infinite
                NumberAnimation { to: 0.25; duration: Theme.ms(450) }
                NumberAnimation { to: 1; duration: Theme.ms(450) }
                onRunningChanged: if (!running) pillAlarm.opacity = 1
            }
        }
    }

    // ringing: a click on the time silences it
    onClicked: m => { if (Ringer.active) { Ringer.confirm(); m.accepted = true } }

    // a timer/alarm went off → open on the focused monitor; resolved → close everywhere
    Connections {
        target: Ringer
        function onOpenPanel(kind) {
            if (!root.here) return;
            root.clockTab = kind === "alarm" ? 1 : 0;
            root.pin();
        }
        function onClosePanel() { root.close() }
    }
    Connections {   // keybinds (qs ipc call clock timer / alarms) → the focused monitor's bar
        target: Alarm
        function onOpenRequested(tab) {
            if (!root.here) return;
            root.clockTab = tab === "alarms" ? 1 : 0;
            if (root.pinned) root.close(); else root.pin();
        }
    }
    onKeyPressed: e => {
        if (Ringer.active && (e.key === Qt.Key_Return || e.key === Qt.Key_Space)) {
            Ringer.confirm(); e.accepted = true; return;   // ringing: Enter/Space = close
        }
        if (e.key === Qt.Key_Tab) root.clockTab = 1 - root.clockTab;
        else if (root.clockTab === 0 && (e.key === Qt.Key_Space || e.key === Qt.Key_Return)) Countdown.toggle();
        else if (root.clockTab === 0 && e.key === Qt.Key_Up) Countdown.adjust(60);
        else if (root.clockTab === 0 && e.key === Qt.Key_Down) Countdown.adjust(-60);
        else if (root.clockTab === 1 && (e.key === Qt.Key_Space || e.key === Qt.Key_Return)) Alarm.add(root.newHour, root.newMinute, root.newDaily);
        else if (root.clockTab === 1 && e.key === Qt.Key_Up) root.adjustNewAlarm(5);
        else if (root.clockTab === 1 && e.key === Qt.Key_Down) root.adjustNewAlarm(-5);
        else return;
        e.accepted = true;
    }

    fullView: Component { Item {
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        // the layers were laid out with the box inside the card: lift them by `shift`
        Item {
            y: -root.shift
            width: parent.width
            height: parent.height + root.shift


            Item {
                id: timerLayer
                width: root.size[0]; height: root.size[1]
                x: Math.round((parent.width - width) / 2)
                opacity: root.mode === 2 ? 1 : 0
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: Theme.ms(root.mode === 2 ? 200 : 80) } }
                // the keyboard (elements/CardNavigation.js): the tabs, then the pane's rows top to bottom
                readonly property string cardLayout: "list"

                // Timer | Alarm
                CardRow {
                    y: Theme.px(32)
                    x: Math.round((parent.width - width) / 2)
                    spacing: Theme.space(1.5)
                    Chip { text: Theme.icon("timer") + "  " + Language.t("clock.timer"); selected: root.clockTab === 0; onClicked: root.clockTab = 0 }
                    Chip { text: Theme.icon("alarm") + "  " + Language.t("clock.alarm"); selected: root.clockTab === 1; onClicked: root.clockTab = 1 }
                }

                // ───── timer ─────
                Item {
                    id: timerPane
                    readonly property string cardLayout: "list"
                    y: Theme.px(36)
                    width: parent.width; height: parent.height - y
                    visible: root.clockTab === 0

                    Row {
                        id: bigTime
                        y: Theme.px(32)
                        x: Math.round((parent.width - width) / 2)
                        readonly property color stateColor: Countdown.finished ? Theme.error : Countdown.running ? Theme.success
                                                          : Countdown.paused ? Theme.warning : Theme.text
                        Text {   // minutes: scroll ±1 min
                            text: String(Math.floor(Countdown.remaining / 60)).padStart(2, "0")
                            color: minWheel.containsMouse ? Theme.accent : bigTime.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(46); font.bold: true
                            WheelArea { id: minWheel; anchors.fill: parent; hoverEnabled: true; onStep: dir => Countdown.adjust(dir * 60) }
                        }
                        Text {
                            text: ":"
                            color: bigTime.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(46); font.bold: true
                        }
                        Text {   // seconds: scroll ±1 s
                            text: String(Countdown.remaining % 60).padStart(2, "0")
                            color: secWheel.containsMouse ? Theme.accent : bigTime.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(46); font.bold: true
                            WheelArea { id: secWheel; anchors.fill: parent; hoverEnabled: true; onStep: dir => Countdown.adjust(dir) }
                        }
                    }
                    Text {
                        y: Theme.px(90)
                        x: Math.round((parent.width - implicitWidth) / 2)
                        text: Countdown.finished ? Language.t("clock.time_s_up") + (Ringer.active ? "  ·  " + Language.t("clock.closes_in_s", { seconds_left: Ringer.secondsLeft }) : "")
                            : Countdown.running ? Language.t("clock.ends_at", { time: DateTime.time(Countdown.endsAt, root.dateTime) })
                            : Countdown.paused ? Language.t("clock.paused")
                            : Language.t("clock.scroll_on_the_minutes_or_seconds")
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    CardRow {
                        y: Theme.px(112)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(1.5)
                        Chip {
                            toggles: false      // an action: a screen reader doesn't say on/off
                            text: Language.t("clock.clear")
                            onClicked: { Countdown.reset(); Countdown.setDuration(0) }
                        }
                        Repeater {
                            model: [-300, -60, 60, 300]
                            delegate: Chip {
                                toggles: false      // an action: a screen reader doesn't say on/off
                                required property int modelData
                                text: (modelData > 0 ? "+" : "−") + Language.t("bar.minutes_short", { n: Math.abs(modelData / 60) })
                                accessibleName: Language.t("bar.minutes", { count: Math.abs(modelData / 60) }) + " " + (modelData > 0 ? Language.t("clock.shift.more") : Language.t("clock.shift.less"))   // not "minus 5 m"
                                onClicked: Countdown.adjust(modelData)
                            }
                        }
                    }
                    CardRow {
                        y: Theme.px(148)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(1)
                        Repeater {
                            model: [1, 3, 5, 10, 15, 25, 45, 60]
                            delegate: Chip {
                                required property int modelData
                                text: String(modelData)
                                padding: Theme.space(2)
                                selected: !Countdown.running && !Countdown.paused && Countdown.duration === modelData * 60
                                onClicked: { Countdown.reset(); Countdown.setDuration(modelData * 60) }
                            }
                        }
                    }
                    CardRow {   // while ringing: restart (same duration) or close
                        y: Theme.px(188)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(3)
                        visible: Countdown.finished
                        Chip {
                            toggles: false      // an action: a screen reader doesn't say on/off
                            anchors.verticalCenter: parent.verticalCenter
                            text: Theme.icon("restart") + "  " + Language.t("clock.restart")
                            onClicked: Ringer.restart()
                        }
                        IconButton { hint: Language.t("clock.stop");
                            icon: Theme.icon("check")
                            primary: true; size: Theme.px(40); iconSize: Theme.px(15)
                            onClicked: Ringer.confirm()
                        }
                    }
                    CardRow {
                        y: Theme.px(188)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(3)
                        visible: !Countdown.finished
                        IconButton { hint: Language.t("clock.reset");
                            anchors.verticalCenter: parent.verticalCenter
                            icon: Theme.icon("restart"); size: Theme.px(32); fg: Theme.textDim
                            onClicked: Countdown.reset()
                        }
                        IconButton { hint: Countdown.running ? Language.t("clock.pause") : Language.t("clock.start");
                            icon: Countdown.running ? Theme.icon("pause") : Theme.icon("play")
                            primary: true; size: Theme.px(40); iconSize: Theme.px(16)
                            onClicked: Countdown.toggle()
                        }
                        IconButton { hint: Language.t("clock.close");
                            anchors.verticalCenter: parent.verticalCenter
                            icon: Theme.icon("close"); size: Theme.px(32); fg: Theme.textDim
                            onClicked: root.close()
                        }
                    }
                }

                // ───── alarms ─────
                Item {
                    id: alarmPane
                    readonly property string cardLayout: "list"
                    y: Theme.px(36)
                    width: parent.width; height: parent.height - y
                    visible: root.clockTab === 1

                    // time picker for a new alarm
                    Row {
                        y: Theme.px(26)
                        x: Math.round((parent.width - width) / 2)
                        readonly property color stateColor: Alarm.ringing ? Theme.error : Theme.text
                        Text {   // hours: scroll ±1 h
                            readonly property int h: Alarm.ringing ? Alarm.ringingAlarm.hour : root.newHour
                            text: DateTime.twelveHour(root.dateTime) ? String(h % 12 || 12) : Language.pad(h)
                            color: newHourWheel.containsMouse ? Theme.accent : parent.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(42); font.bold: true
                            WheelArea { id: newHourWheel; anchors.fill: parent; hoverEnabled: true; onStep: dir => root.adjustNewAlarm(dir * 60) }
                        }
                        Text {
                            text: ":"
                            color: parent.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(42); font.bold: true
                        }
                        Text {   // minutes: scroll ±1 min
                            text: Language.pad(Alarm.ringing ? Alarm.ringingAlarm.minute : root.newMinute)
                            color: newMinWheel.containsMouse ? Theme.accent : parent.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(42); font.bold: true
                            WheelArea { id: newMinWheel; anchors.fill: parent; hoverEnabled: true; onStep: dir => root.adjustNewAlarm(dir) }
                        }
                        Text {   // AM / PM on a 12-hour clock
                            visible: DateTime.twelveHour(root.dateTime)
                            anchors.baseline: parent.children[0].baseline
                            leftPadding: Theme.space(1.5)
                            text: Language.locale.toString(new Date(2000, 0, 1, Alarm.ringing ? Alarm.ringingAlarm.hour : root.newHour), "AP")
                            color: parent.stateColor
                            font.family: Theme.font; font.pixelSize: Theme.px(18); font.bold: true
                        }
                    }
                    Text {
                        y: Theme.px(80)
                        x: Math.round((parent.width - implicitWidth) / 2)
                        text: Alarm.ringing ? (Alarm.ringingAlarm.label || Language.t("clock.wake_up")) + (Ringer.active ? "  ·  " + Language.t("clock.closes_in_s", { seconds_left: Ringer.secondsLeft }) : "") : Language.t("clock.scroll_the_hours_or_minutes_then")
                        color: Alarm.ringing ? Theme.error : Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    CardRow {
                        y: Theme.px(100)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(1.5)
                        Repeater {
                            model: [-60, -5, 5, 60]
                            delegate: Chip {
                                toggles: false      // an action: a screen reader doesn't say on/off
                                required property int modelData
                                text: (modelData > 0 ? "+" : "−") + (Math.abs(modelData) === 60 ? Language.t("bar.hours_short", { n: 1 }) : Language.t("bar.minutes_short", { n: Math.abs(modelData) }))
                                accessibleName: Language.t("bar.minutes", { count: Math.abs(modelData) }) + " " + (modelData > 0 ? Language.t("clock.shift.more") : Language.t("clock.shift.less"))
                                onClicked: root.adjustNewAlarm(modelData)
                            }
                        }
                    }
                    CardRow {
                        y: Theme.px(134)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(1)
                        Repeater {
                            model: ["06:00", "06:30", "07:00", "07:30", "08:00"]
                            delegate: Chip {
                                required property string modelData
                                text: DateTime.time(new Date(2000, 0, 1, ...modelData.split(":").map(Number)).getTime(), root.dateTime)
                                padding: Theme.space(1.5)
                                selected: Language.pad(root.newHour) + ":" + Language.pad(root.newMinute) === modelData
                                onClicked: { const hm = modelData.split(":").map(Number); root.newHour = hm[0]; root.newMinute = hm[1] }
                            }
                        }
                    }
                    // add
                    CardRow {
                        y: Theme.px(170)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(3)
                        visible: !Alarm.ringing
                        Chip {
                            anchors.verticalCenter: parent.verticalCenter
                            text: Language.t("clock.every_day")
                            selected: root.newDaily
                            onClicked: root.newDaily = !root.newDaily
                        }
                        IconButton { hint: Language.t("clock.add_the_alarm");
                            icon: Theme.icon("plus")
                            primary: true; size: Theme.px(40); iconSize: Theme.px(15)
                            onClicked: Alarm.add(root.newHour, root.newMinute, root.newDaily)
                        }
                        IconButton { hint: Language.t("clock.close");
                            anchors.verticalCenter: parent.verticalCenter
                            icon: Theme.icon("close"); size: Theme.px(32); fg: Theme.textDim
                            onClicked: root.close()
                        }
                    }
                    // while ringing
                    CardRow {
                        y: Theme.px(170)
                        x: Math.round((parent.width - width) / 2)
                        spacing: Theme.space(3)
                        visible: Alarm.ringing
                        Chip { toggles: false;   // "restart" for an alarm = ring again in 5 min
                            anchors.verticalCenter: parent.verticalCenter
                            text: Theme.icon("snooze") + "  " + Language.t("clock.snooze_5_min_2")
                            onClicked: Ringer.restart()
                        }
                        IconButton { hint: Language.t("clock.stop");
                            icon: Theme.icon("check")
                            primary: true; size: Theme.px(40); iconSize: Theme.px(15)
                            onClicked: Ringer.confirm()
                        }
                    }

                    // the list
                    Rectangle { x: Theme.px(18); y: Theme.px(222); width: parent.width - Theme.px(36); height: Theme.px(1); color: Theme.bgHigh }
                    Text {
                        x: Theme.px(18); y: Theme.px(230)
                        text: Alarm.alarms.length === 0 ? Language.t("clock.no_alarms_yet") : Language.t("clock.alarms", { count: Alarm.alarms.length })
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    ListView {
                        id: alarmList
                        readonly property string cardLayout: "list"
                        readonly property bool announcePosition: true
                        x: Theme.px(10); y: Theme.px(250)
                        width: parent.width - Theme.px(20)
                        height: parent.height - y - Theme.px(10)
                        clip: true
                        spacing: Theme.space(0.5)
                        boundsBehavior: Flickable.StopAtBounds
                        model: Alarm.alarms
                        delegate: Rectangle {
                            id: arow
                            required property var modelData
                            readonly property bool isRinging: Alarm.ringing && Alarm.ringingAlarm.id === modelData.id
                            readonly property bool active: modelData.enabled || modelData.snoozeUntil > 0
                            width: alarmList.width
                            height: Theme.px(42)
                            radius: Theme.px(8)
                            color: arow.isRinging ? Qt.alpha(Theme.error, 0.15) : arma.containsMouse ? Theme.bgRaised : "transparent"
                            readonly property string cardLayout: "row"     // on, every day, delete: ←/→
                            RowArea { id: arma; cursorShape: Qt.ArrowCursor }

                            // on / off; a screen reader hears which alarm: its time and what's shown under it, then on or off
                            IconButton { hint: { Alarm.now; return Alarm.shownTime(arow.modelData, root.dateTime) + ", " + (arow.modelData.label ? arow.modelData.label + ", " : "")
                                                 + (arow.isRinging ? Language.t("clock.ringing") : Alarm.describe(arow.modelData)) }
                                toggleable: true; isOn: arow.active
                                x: Theme.px(6)
                                anchors.verticalCenter: parent.verticalCenter
                                size: Theme.px(30); iconSize: Theme.px(13)
                                icon: arow.active || arow.isRinging ? Theme.icon("alarm") : Theme.icon("alarmOff")
                                fg: arow.isRinging ? Theme.error : arow.active ? Theme.success : Theme.textFaint
                                onClicked: Alarm.toggle(arow.modelData.id)
                            }
                            Text {
                                x: Theme.px(44); y: Theme.px(4)
                                text: Alarm.shownTime(arow.modelData, root.dateTime)
                                color: arow.isRinging ? Theme.error : arow.active ? Theme.text : Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.px(17); font.bold: true
                            }
                            Text {
                                x: Theme.px(44); y: Theme.px(25)
                                width: parent.width - x - Theme.px(80)
                                elide: Text.ElideRight
                                text: { Alarm.now; return (arow.modelData.label ? arow.modelData.label + "  ·  " : "") + (arow.isRinging ? Language.t("clock.ringing") : Alarm.describe(arow.modelData)) }
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            }
                            IconButton { hint: Language.t("clock.every_day_2"); toggleable: true;   // repeat every day
                                anchors.right: delBtn.left; anchors.rightMargin: Theme.space(0.5)
                                anchors.verticalCenter: parent.verticalCenter
                                size: Theme.px(28); iconSize: Theme.px(11)
                                icon: Theme.icon("repeat")
                                toggled: arow.modelData.daily
                                fg: Theme.textFaint
                                onClicked: Alarm.setDaily(arow.modelData.id, !arow.modelData.daily)
                            }
                            IconButton { hint: Language.t("clock.delete");   // delete
                                id: delBtn
                                anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                                anchors.verticalCenter: parent.verticalCenter
                                size: Theme.px(28); iconSize: Theme.px(11)
                                icon: Theme.icon("close")
                                fg: Theme.textDim
                                onClicked: Alarm.remove(arow.modelData.id)
                            }
                        }
                    }
                }
            }
        }
    } }
}
