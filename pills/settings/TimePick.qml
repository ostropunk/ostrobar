import QtQuick
import qs.elements

// an automation's start or end, picked, never typed as a code: a time of day, or sunrise / sunset
// with how long before or after (config.json keeps "07:30", "sunset-00:30": Automations.timeParts)
CardFlow {
    id: tp
    property string label               // "Starts" / "Ends"
    property string spec                // as config.json has it
    property string fallback: "07:00"   // the time when "Time" is picked from the sun
    property string navId: ""           // (its drop-downs': DropDown navId)
    property var host                   // SettingsPill (for its drop-downs: DropDown.host)
    property bool fixed: false          // what it counts from is chosen elsewhere (När: light, dark,
                                        // clock times): no choice of it here; the sun named after the offset
    signal picked(string spec)
    signal escaped()                    // Esc in a field
    // (null: not set, or not a time: nothing chosen, a hand-written "from" without its "to")
    readonly property var parts: Automations.timeParts(spec)
    readonly property string atNow: parts ? parts.at : ""
    readonly property int offset: parts ? parts.offset : 0
    property bool before: offset < 0            // (kept while the amount is 0: "before" picked first)
    onSpecChanged: before = offset < 0
    property bool bad: false                    // what was typed last isn't a time
    function send(p) { bad = false; picked(Automations.timeSpec(p)) }
    // "H:MM", "HH:MM" or minutes → minutes; "" → 0; else -1
    function minutes(t) {
        const s = t.trim(), m = /^(\d{1,2}):(\d{2})$/.exec(s);
        if (s === "") return 0;
        if (m) return +m[2] < 60 ? +m[1] * 60 + +m[2] : -1;
        return /^\d+$/.test(s) ? +s : -1;
    }
    function hhmm(n) { return String(Math.floor(n / 60)).padStart(2, "0") + ":" + String(n % 60).padStart(2, "0") }
    width: parent.width; spacing: Theme.space(1)
    Text { height: Theme.px(24); width: tp.host ? tp.host.autoLabelWidth : Theme.px(70); verticalAlignment: Text.AlignVCenter; text: tp.label; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
    DropDown {
        host: tp.host
        visible: !tp.fixed
        label: tp.label; navId: tp.navId + "-at"
        options: [["time", Language.t("settings.time")], ["sunrise", Language.cap(Language.t("settings.sunrise"))], ["sunset", Language.cap(Language.t("settings.sunset"))]]
        value: tp.atNow
        onChosen: v => tp.send(v === "time" ? { at: "time", time: tp.fallback, offset: 0 } : { at: v, time: "", offset: tp.atNow === "time" ? 0 : tp.offset })
    }
    SettingsField {
        onEscaped: tp.escaped()
        visible: tp.atNow === "time"
        width: Theme.px(70)
        value: tp.parts?.time ?? ""
        placeholder: Language.t("settings.hh_mm")
        accessibleName: Language.t("settings.choice_in", { label: tp.label, choice: Language.t("settings.hh_mm") })   // (not the drop-down's "Starts: Time")
        onPicked: t => { const p = Automations.timeParts(t); if (p && p.at === "time") tp.send(p); else tp.bad = true }
    }
    DropDown {
        host: tp.host
        visible: tp.atNow === "sunrise" || tp.atNow === "sunset"
        label: tp.label; navId: tp.navId + "-sign"
        options: [[true, Language.cap(Language.t("settings.before"))], [false, Language.cap(Language.t("settings.after"))]]
        value: tp.before
        onChosen: v => {
            tp.before = v;
            const a = Math.abs(tp.offset);
            if (a) tp.send({ at: tp.atNow, time: "", offset: v ? -a : a });
        }
    }
    SettingsField {
        onEscaped: tp.escaped()
        visible: tp.atNow === "sunrise" || tp.atNow === "sunset"
        width: Theme.px(70)
        value: tp.offset ? tp.hhmm(Math.abs(tp.offset)) : ""
        placeholder: "00:00"
        accessibleName: Language.t("settings.how_long_before_or_after", { label: tp.label })
        onPicked: t => {
            const n = tp.minutes(t);
            if (n < 0 || n > 720) { tp.bad = true; return }
            tp.send({ at: tp.atNow, time: "", offset: tp.before ? -n : n });
        }
    }
    Text {      // "… 00:30 sunset"
        height: Theme.px(24); verticalAlignment: Text.AlignVCenter
        visible: tp.fixed && (tp.atNow === "sunrise" || tp.atNow === "sunset")
        text: tp.atNow === "sunrise" ? Language.t("settings.sunrise") : Language.t("settings.sunset")
        color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
    Text {
        height: Theme.px(24); verticalAlignment: Text.AlignVCenter
        visible: tp.bad
        text: Language.t("settings.not_a_time_hh_mm")
        color: Theme.error; font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }
}
