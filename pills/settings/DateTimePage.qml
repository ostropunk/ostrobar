import QtQuick
import qs.elements

// Date and time (config.json "dateTime"): set once, so only in All settings
CardList {
    property var pill              // SettingsPill
    spacing: 0
    id: dtp
    width: parent ? parent.width : 0
    property date now: new Date()
    Timer { interval: 20000; repeat: true; running: dtp.visible; onTriggered: dtp.now = new Date() }
    function cap(s) { return s ? s[0].toUpperCase() + s.slice(1) : s }
    // what a choice would look like, today
    function dateIn(v) { return DateTime.date(now, { date: v || "iso" }) }
    readonly property var presets: ["", "dmy", "mdy", "dots", "long", "language"]

    FormRow {
        label: Language.t("settings.clock")
        Choices {
            host: pill
            label: Language.t("settings.clock")
            group: "dateTime"; key: "clock"
            language: /a/i.test(Language.locale.timeFormat(Locale.ShortFormat)) ? "12h" : "24h"
            choices: [["24h", Language.t("settings.24_hour", { time: DateTime.time(dtp.now, { clock: "24h" }) })],
                      ["12h", Language.t("settings.12_hour", { time: DateTime.time(dtp.now, { clock: "12h" }) })]]
        }
    }
    FormRow {
        label: Language.t("settings.date")
        Choices {
            host: pill
            id: dateChoices
            label: Language.t("settings.date")
            group: "dateTime"; key: "date"
            // "" is ISO; the language's own short date only when it looks like none of the others (else
            // the one it looks like is on while it is); then a pattern of your own
            choices: dtp.presets.filter(v => v !== "language" || !dtp.presets.some(o => o !== v && dtp.dateIn(o) === dtp.dateIn(v)))
                                .map(v => [v, dtp.dateIn(v)]).concat([["own", Language.cap(Language.t("settings.your_own"))]])
            sameAs: ({ "language": dtp.presets.find(o => o !== "language" && dtp.dateIn(o) === dtp.dateIn("language")) })
            ownKey: "own"
        }
    }
    FormRow {      // a pattern of your own: Qt's letters (d, ddd, M, MMM, yyyy …), only when it's chosen
        visible: dateChoices.ownShown
        label: Language.t("settings.your_own")
        Rectangle {
            id: patternBox
            width: Theme.px(170); height: Theme.control; radius: Theme.px(6)
            color: Theme.bgRaised
            border.width: Theme.px(1); border.color: pattern.activeFocus ? Theme.accent : "transparent"
            TextInput {
                id: pattern
                Accessible.name: Language.t("settings.your_own")
                Accessible.ignored: !visible
                anchors.fill: parent; anchors.leftMargin: Theme.space(2); anchors.rightMargin: Theme.space(2)
                verticalAlignment: TextInput.AlignVCenter
                maximumLength: 40
                selectByMouse: true
                activeFocusOnTab: true
                color: Theme.text; selectionColor: Theme.bgSelect
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                readonly property string own: dtp.presets.includes(dateChoices.current) ? "" : dateChoices.current
                text: own
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    visible: !pattern.text && !pattern.preeditText
                    text: "ddd d MMM yyyy"
                    color: Theme.textFaint
                    font: pattern.font
                }
                function apply() { if (text.trim() !== own && text.trim()) dateChoices.choose(text.trim()) }
                Keys.onReturnPressed: e => { apply(); pill.takeFocus(); e.accepted = true }
                Keys.onEnterPressed: e => { apply(); pill.takeFocus(); e.accepted = true }
                Keys.onEscapePressed: e => { text = own; pill.focusCard(); e.accepted = true }
                onActiveFocusChanged: if (!activeFocus) apply()
            }
        }
        Text {      // what it gives
            height: Theme.control; verticalAlignment: Text.AlignVCenter
            visible: pattern.text.trim() !== ""
            text: "→ " + Language.locale.toString(dtp.now, pattern.text.trim())
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    FormRow {
        label: Language.t("settings.week_starts_on")
        Choices {
            host: pill
            label: Language.t("settings.week_starts_on")
            group: "dateTime"; key: "weekStart"
            language: ["sunday", "monday", "", "", "", "", "saturday"][Language.locale.firstDayOfWeek % 7] || "monday"
            choices: [["monday", dtp.cap(Language.locale.dayName(1))],
                      ["sunday", dtp.cap(Language.locale.dayName(0))],
                      ["saturday", dtp.cap(Language.locale.dayName(6))]]
        }
    }
    FormRow {      // (the default's value takes the entry out)
        label: Language.t("settings.week_numbers_in_the_calendar")
        OnOff {
            name: Language.t("settings.week_numbers_in_the_calendar")
            on: DateTime.weekNumbers()
            onTurned: v => Config.setMembers("dateTime", { weekNumbers: v === (Config.defaults.dateTime?.weekNumbers ?? true) ? null : v })
        }
    }
    Gap {}
    Note { text: "* " + Language.t("settings.the_default_for_the_chosen_language") }
    Note { text: Language.t("settings.a_pill_can_have_its_own") }
}
