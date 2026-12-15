import QtQuick
import qs.elements

// Automations: things by themselves, by the clock, the sun, the days and the weather (a form: only
// what applies, one setting a row: docs/explanation/decisions.md)
// (Automations.qml); the whole list is written into config.json's "automations" at each change,
// one per line
CardList {
    id: rp
    property var pill              // SettingsPill
    width: parent ? parent.width : 0
    spacing: Theme.space(2)
    readonly property var automations: JSON.parse(JSON.stringify(Config.automations))
    readonly property bool anyNight: automations.some(r => r.nightLight !== undefined && r.nightLight !== false)
    function save(list) {
        Config.setValue("automations", list.length ? list : null);
        if (!list.length) Config.setValue("automationsOn", null);     // none: nothing to switch
    }
    function change(i, k, v) { const o = {}; o[k] = v; changes(i, o) }
    // several keys at once (null: taken out)
    function changes(i, o) {
        const l = JSON.parse(JSON.stringify(automations));
        for (const k of Object.keys(o)) {
            const v = o[k];
            if (v === undefined || v === null || v === "" || Array.isArray(v) && !v.length) delete l[i][k];
            else l[i][k] = v;
        }
        save(l);
    }
    function move(i, d) {
        const l = JSON.parse(JSON.stringify(automations)), j = i + d;
        if (j < 0 || j >= l.length) return;
        [l[i], l[j]] = [l[j], l[i]];
        save(l);
    }
    function remove(i) { const l = JSON.parse(JSON.stringify(automations)); l.splice(i, 1); save(l) }
    // "from" and "to" both (null: neither, all day), in one write
    function setTimes(i, t) {
        const l = JSON.parse(JSON.stringify(automations));
        if (t) { l[i].from = t.from; l[i].to = t.to } else { delete l[i].from; delete l[i].to }
        save(l);
    }
    // an automation's "repeat" changed by `patch` (a key null: taken out); every day with nothing
    // else: no "repeat". A start is set (today) where the pattern needs one: a month's or a year's
    // day, an interval; a week without days: today's weekday. Another "every": its days go.
    function setRepeat(i, patch) {
        const l = JSON.parse(JSON.stringify(automations));
        const was = l[i].repeat && typeof l[i].repeat === "object" ? l[i].repeat : {};
        const r = Object.assign({}, was, patch);
        if (patch.every !== undefined && patch.every !== (was.every ?? "day")) { delete r.days; delete r.between }
        for (const k of Object.keys(r))
            if (r[k] === null || r[k] === undefined || r[k] === "" || Array.isArray(r[k]) && !r[k].length) delete r[k];
        if (r.interval !== undefined && !(r.interval > 1)) delete r.interval;
        const today = new Date();
        const md = Automations.dateText(today).slice(5);
        if (r.every === "year" && !r.between && !r.start) r.between = [md, md];
        if (!r.start && (r.every === "month" || r.interval)) r.start = Automations.dateText(today);
        if (r.every === "week" && !r.days && !r.start) r.days = [Automations.weekdayOf(today)];
        if (r.every === "week" && Array.isArray(r.days))      // (Monday first, as written by hand)
            r.days.sort((x, y) => Automations.weekdays.indexOf(x) - Automations.weekdays.indexOf(y));
        if ((r.every ?? "day") === "day" && !r.interval && !r.start && !r.until) delete l[i].repeat;
        else { if (!r.every) r.every = "day"; l[i].repeat = r }
        save(l);
    }
    // the weekdays from the week's first day (DateTime.weekStart), each [key, short name, long name]
    readonly property var weekdayChips: {
        const first = (DateTime.weekStart() + 6) % 7;      // (Monday 0)
        const out = [];
        for (let k = 0; k < 7; k++) {
            const w = (first + k) % 7, q = (w + 1) % 7;     // (Qt's dayName: Sunday 0)
            out.push([Automations.weekdays[w], Language.locale.dayName(q, Locale.ShortFormat), Language.locale.dayName(q, Locale.LongFormat)]);
        }
        return out;
    }
    // "variant" and "theme" together, in one write (null: taken out)
    function setLook(i, variant, theme) {
        const l = JSON.parse(JSON.stringify(automations));
        if (variant) l[i].variant = variant; else delete l[i].variant;
        if (theme) l[i].theme = theme; else delete l[i].theme;
        save(l);
    }
    function add() { save(JSON.parse(JSON.stringify(automations)).concat([{ from: "sunset", to: "sunrise", variant: "dark" }])) }
    // a word or a list in an automation → a list
    function listOf(v) { return v === undefined ? [] : [].concat(v) }
    function toggled(v, x) { const l = listOf(v); return l.includes(x) ? l.filter(y => y !== x) : l.concat([x]) }
    function one(l) { return l.length === 1 ? l[0] : l }
    readonly property var weatherWords: ({ clear: Language.t("settings.clear_sky"), partly: Language.t("settings.partly_cloudy"), cloudy: Language.t("settings.cloudy"), fog: Language.t("settings.fog"),
                                          rain: Language.t("settings.rain"), sleet: Language.t("settings.sleet"), snow: Language.t("settings.snow"), thunder: Language.t("settings.thunder") })

    Note { text: Language.t("settings.each_automation_holds_while_its") }
    CardRow {
        visible: rp.automations.length > 0
        x: Theme.px(6); spacing: Theme.space(2)
        Chip { id: automationsOn; text: Language.t("settings.follow_the_automations"); selected: Automations.on; accent: Theme.accent; onClicked: Automations.setOn(!selected) }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            width: rp.width - automationsOn.width - Theme.px(30); wrapMode: Text.WordWrap
            text: Automations.on ? (Automations.status || Language.t("settings.no_automation_now")) : Language.t("settings.off_nothing_changes_by_itself")
            color: Theme.textFaint; font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    // by count, each card reading its automation: an edit (saved on leaving a field) changes
    // the list, and a list as the model made every card anew: Tab lost its place
    Repeater {
        model: rp.automations.length
        delegate: Rectangle {
            id: card
            required property int index
            readonly property var r: rp.automations[index] ?? ({})
            width: rp.width; height: body.height + Theme.px(20); radius: Theme.px(10)
            color: "transparent"
            border.width: Theme.px(1); border.color: Theme.border
            CardList {
                id: body
                x: Theme.px(12); y: Theme.px(10); width: parent.width - Theme.px(24)
                spacing: Theme.space(1.5)
                Item {
                    width: parent.width; height: Theme.px(22)
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: Language.t("settings.automation", { index: card.index + 1 })
                        color: Theme.accent; font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
                    }
                    CardRow {
                        anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                        spacing: Theme.space(3)
                        Repeater {
                            // signs on screen; a screen reader says what each does, to which automation
                            model: [["↑", -1, "settings.move_automation_up"], ["↓", 1, "settings.move_automation_down"], ["✕", 0, "settings.remove_automation"]]
                            Chip {
                                required property var modelData
                                visible: modelData[1] === 0 || (card.index + modelData[1] >= 0 && card.index + modelData[1] < rp.automations.length)
                                text: modelData[0]
                                accessibleName: Language.t(modelData[2], { index: card.index + 1 })
                                toggles: false
                                implicitHeight: Theme.px(22); padding: Theme.space(1.5)
                                onClicked: modelData[1] === 0 ? rp.remove(card.index) : rp.move(card.index, modelData[1])
                            }
                        }
                    }
                }
                // ── when: all day, while it's light / dark (sunrise and sunset, ± hh:mm), clock times;
                // "mixed": a hand-written mix (sunset to 07:00), each end its own choice then ──
                CardFlow {
                    id: whenRow
                    readonly property string mode: {
                        const r = card.r;
                        if (r.from === undefined && r.to === undefined) return "all";
                        const f = Automations.timeParts(r.from), t = Automations.timeParts(r.to);
                        if (f && t && f.at === "sunrise" && t.at === "sunset") return "light";
                        if (f && t && f.at === "sunset" && t.at === "sunrise") return "dark";
                        if (f && t && f.at === "time" && t.at === "time") return "time";
                        return "mixed";
                    }
                    width: parent.width; spacing: Theme.space(1)
                    Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.when"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                    DropDown {
                        host: pill
                        label: Language.t("settings.when"); navId: card.index + "-when"
                        options: [["all", Language.t("settings.all_day")], ["light", Language.t("settings.when_light")], ["dark", Language.t("settings.when_dark")],
                                  ["time", Language.t("settings.time")]].concat(whenRow.mode === "mixed" ? [["mixed", Language.t("settings.mixed")]] : [])
                        value: whenRow.mode
                        onChosen: v => rp.setTimes(card.index, v === "light" ? { from: "sunrise", to: "sunset" } : v === "dark" ? { from: "sunset", to: "sunrise" }
                                                              : v === "time" ? { from: "22:00", to: "07:00" } : null)
                    }
                }
                TimePick {
                    visible: whenRow.mode !== "all"
                    fixed: whenRow.mode !== "mixed"
                    host: pill; onEscaped: pill.focusCard()
                    label: Language.t("settings.starts"); spec: card.r.from ?? ""; fallback: "18:00"; navId: card.index + "-from"
                    onPicked: v => rp.change(card.index, "from", v)
                }
                TimePick {
                    visible: whenRow.mode !== "all"
                    fixed: whenRow.mode !== "mixed"
                    host: pill; onEscaped: pill.focusCard()
                    label: Language.t("settings.ends"); spec: card.r.to ?? ""; fallback: "07:00"; navId: card.index + "-to"
                    onPicked: v => rp.change(card.index, "to", v)
                }
                // ── repeat: one row each: every day / week / month / year; a week's days; the interval;
                // from / until (a year: two days of it, every year; else the series' first and last day) ──
                Column {
                    id: repeatRow
                    readonly property var rep: card.r.repeat && typeof card.r.repeat === "object" ? card.r.repeat : ({})
                    readonly property string every: rep.every ?? "day"
                    readonly property var startDay: Automations.dateOf(rep.start)
                    // "between" as a plain list (card.r comes through a model: its lists aren't
                    // JS arrays there, Array.isArray says no), or null
                    readonly property var between: rep.between && rep.between.length === 2 ? [String(rep.between[0]), String(rep.between[1])] : null
                    // the series' dates: only once it repeats other than every day (or they're set)
                    readonly property bool datesShown: every !== "day" || rep.start !== undefined || rep.until !== undefined || rep.interval > 1
                    property bool bad: false
                    function date(t, key) {
                        if (t !== "" && !Automations.dateOf(t)) { bad = true; return }
                        bad = false;
                        rp.setRepeat(card.index, { [key]: t === "" ? null : Automations.dateText(Automations.dateOf(t)) });
                    }
                    function yearDay(t, k) {        // "MM-DD" into "between" (the other end too, if it has none)
                        const m = /^\s*(\d{1,2})-(\d{1,2})\s*$/.exec(t);
                        if (!m || +m[1] < 1 || +m[1] > 12 || +m[2] < 1 || +m[2] > 31) { bad = true; return }
                        bad = false;
                        const b = between ? between.slice() : ["", ""];
                        b[k] = String(+m[1]).padStart(2, "0") + "-" + String(+m[2]).padStart(2, "0");
                        if (!b[1 - k]) b[1 - k] = b[k];
                        rp.setRepeat(card.index, { between: b });
                    }
                    width: parent.width; spacing: Theme.space(1)
                    CardFlow {
                        width: parent.width; spacing: Theme.space(1)
                        Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.repeats"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                        DropDown {
                            host: pill
                            label: Language.t("settings.repeats"); navId: card.index + "-every"
                            options: [["day", Language.t("settings.every_day")], ["week", Language.t("settings.every_week")], ["month", Language.t("settings.every_month")], ["year", Language.t("settings.every_year")]]
                            value: repeatRow.every
                            onChosen: v => rp.setRepeat(card.index, { every: v })
                        }
                        Text {     // which day of the month / year: the start's
                            height: Theme.px(24); verticalAlignment: Text.AlignVCenter
                            visible: (repeatRow.every === "month" && repeatRow.rep.days === undefined || repeatRow.every === "year" && repeatRow.rep.between === undefined) && repeatRow.startDay !== null
                            text: !repeatRow.startDay ? "" : repeatRow.every === "year" ? Language.locale.toString(repeatRow.startDay, "d MMMM")
                                                            : Language.t("settings.day_n", { n: repeatRow.startDay.getDate() })
                            color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                    }
                    CardFlow {     // a week's days (several: chips)
                        visible: repeatRow.every === "week"
                        width: parent.width; spacing: Theme.space(1)
                        Item { width: pill.autoLabelWidth; height: Theme.px(22) }
                        Repeater {
                            model: rp.weekdayChips
                            Chip {
                                required property var modelData
                                text: modelData[1]; accessibleName: modelData[2]
                                implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                selected: rp.listOf(repeatRow.rep.days).map(x => String(x).toLowerCase().slice(0, 3)).includes(modelData[0])
                                          || repeatRow.rep.days === undefined && repeatRow.startDay !== null && Automations.weekdayOf(repeatRow.startDay) === modelData[0]
                                accent: Theme.accent
                                onClicked: rp.setRepeat(card.index, { days: rp.toggled(repeatRow.rep.days === undefined && repeatRow.startDay ? [Automations.weekdayOf(repeatRow.startDay)] : repeatRow.rep.days, modelData[0]) })
                            }
                        }
                    }
                    CardFlow {     // the interval
                        width: parent.width; spacing: Theme.space(1)
                        Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.cap(Language.t("settings.interval")); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                        SettingsField { onEscaped: pill.focusCard();
                            width: Theme.px(36)
                            value: repeatRow.rep.interval > 1 ? String(repeatRow.rep.interval) : ""
                            placeholder: "1"
                            accessibleName: Language.t("settings.interval_spoken")
                            onPicked: t => { if (/^\d{0,3}$/.test(t)) rp.setRepeat(card.index, { interval: t === "" ? null : parseInt(t) }) }
                        }
                    }
                    Repeater {     // from / until
                        model: [0, 1]
                        CardFlow {
                            id: dateRow
                            required property int modelData
                            readonly property string word: Language.cap(Language.t(modelData === 0 ? "settings.first_day" : "settings.last_day"))
                            readonly property bool year: repeatRow.every === "year"
                            visible: year || repeatRow.datesShown
                            width: parent.width; spacing: Theme.space(1)
                            Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: dateRow.word; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                            SettingsField { onEscaped: pill.focusCard();
                                width: dateRow.year ? Theme.px(60) : Theme.px(96)
                                value: dateRow.year ? (repeatRow.between ? repeatRow.between[dateRow.modelData] : "")
                                                    : (dateRow.modelData === 0 ? repeatRow.rep.start : repeatRow.rep.until) ?? ""
                                placeholder: dateRow.year ? Language.t("settings.mm_dd") : Language.t("settings.yyyy_mm_dd")
                                accessibleName: Language.t("settings.choice_in", { label: Language.t("settings.repeats"), choice: dateRow.word })
                                onPicked: t => dateRow.year ? repeatRow.yearDay(t, dateRow.modelData) : repeatRow.date(t, dateRow.modelData === 0 ? "start" : "until")
                            }
                            Text {
                                height: Theme.px(24); verticalAlignment: Text.AlignVCenter
                                visible: repeatRow.bad && dateRow.modelData === 1
                                text: Language.t("settings.not_a_date")
                                color: Theme.error; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                        }
                    }
                }
                CardFlow {     // the weather (several: chips)
                    width: parent.width; spacing: Theme.space(1)
                    Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.weather"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                    Repeater {
                        model: Automations.weathers
                        Chip {
                            required property string modelData
                            text: rp.weatherWords[modelData] ?? modelData
                            implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                            selected: rp.listOf(card.r.weather).includes(modelData); accent: Theme.accent
                            onClicked: rp.change(card.index, "weather", rp.one(rp.toggled(card.r.weather, modelData)))
                        }
                    }
                }
                // ── temperature: a row for below, one for above: + / − (a drop-down) and its degrees (°C) ──
                Column {
                    id: tempRow
                    readonly property var t: card.r.temperature && typeof card.r.temperature === "object" ? card.r.temperature : ({})
                    property bool bad: false
                    // one side set to `n` °C (null: taken out)
                    function put(key, n) {
                        const o = Object.assign({}, t);
                        if (n === null) delete o[key]; else o[key] = n;
                        rp.change(card.index, "temperature", Object.keys(o).length ? o : null);
                    }
                    width: parent.width; spacing: Theme.space(1)
                    Repeater {
                        model: ["below", "above"]
                        CardFlow {
                            id: bound
                            required property string modelData
                            required property int index
                            readonly property string word: modelData === "below" ? Language.t("settings.below") : Language.t("settings.above")
                            readonly property var n: typeof tempRow.t[modelData] === "number" ? tempRow.t[modelData] : null
                            property bool minus: n !== null && n < 0       // (kept while there's no number yet)
                            onNChanged: if (n !== null && n !== 0) minus = n < 0
                            width: parent.width; spacing: Theme.space(1)
                            Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: bound.index === 0 ? Language.t("settings.temperature") : ""; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                            Text { height: Theme.px(24); verticalAlignment: Text.AlignVCenter; text: bound.word; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                            DropDown {
                                host: pill
                                label: Language.t("settings.choice_in", { label: Language.t("settings.temperature"), choice: bound.word })
                                navId: card.index + "-temp-" + bound.modelData
                                options: [[false, "+"], [true, "−"]]
                                value: bound.minus
                                onChosen: v => { bound.minus = v; if (bound.n) tempRow.put(bound.modelData, (v ? -1 : 1) * Math.abs(bound.n)) }
                            }
                            SettingsField { onEscaped: pill.focusCard();
                                width: Theme.px(44)
                                value: bound.n !== null ? String(Math.abs(bound.n)) : ""
                                placeholder: "°C"
                                accessibleName: Language.t("settings.choice_in", { label: Language.t("settings.temperature"), choice: bound.word }) + " " + Language.t("bar.degrees_celsius")
                                onPicked: text => {
                                    // (a sign typed too wins over the drop-down's: "-3", "−3", "+3")
                                    const m = /^([-+−]?)\s*(\d+(?:[.,]\d+)?)$/.exec(text.trim());
                                    if (text.trim() !== "" && !m) { tempRow.bad = true; return }
                                    tempRow.bad = false;
                                    if (!m) { tempRow.put(bound.modelData, null); return }
                                    const minus = m[1] ? m[1] !== "+" : bound.minus;
                                    tempRow.put(bound.modelData, (minus ? -1 : 1) * parseFloat(m[2].replace(",", ".")));
                                }
                            }
                            Text { height: Theme.px(24); verticalAlignment: Text.AlignVCenter; text: "°C"; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                            Text {
                                height: Theme.px(24); verticalAlignment: Text.AlignVCenter
                                visible: tempRow.bad && bound.index === 1
                                text: Language.t("settings.not_a_number")
                                color: Theme.error; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                        }
                    }
                }
                CardFlow {     // an app: while a window of it is open (window classes, comma between)
                    width: parent.width; spacing: Theme.space(1)
                    Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.app"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                    SettingsField { onEscaped: pill.focusCard();
                        width: Theme.px(220)
                        value: rp.listOf(card.r.app).join(", ")
                        placeholder: Language.t("settings.window_classes_comma_between")
                        accessibleName: Language.t("settings.app")
                        onPicked: t => rp.change(card.index, "app", rp.one(t.split(",").map(x => x.trim()).filter(x => x)))
                    }
                }
                // ── then: a row for each thing it sets, its on / off on the left, its input while on ──
                Text { height: Theme.px(24); verticalAlignment: Text.AlignVCenter; text: Language.t("settings.then"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                // the theme: which (the same as now: only its light / dark changes, "variant"; or one of
                // the themes, "theme": "nord/dark"), then its variant: a row each
                Column {
                    id: themeRows
                    readonly property bool on: !!(card.r.variant || card.r.theme)
                    readonly property string scheme: card.r.theme ? String(card.r.theme).split("/")[0] : ""
                    readonly property string variant: card.r.theme ? String(card.r.theme).split("/").slice(1).join("/") : (card.r.variant ?? "")
                    // the variant of `scheme` nearest a light / dark one (its first if none matches)
                    function variantFor(scheme, light) {
                        const vs = Catalog.variantsOf(scheme);
                        return (vs.find(v => (v.spec.light === true) === light) ?? vs[0])?.variant ?? "dark";
                    }
                    readonly property bool light: card.r.theme ? (Catalog.specs[card.r.theme]?.light === true) : card.r.variant === "light"
                    width: parent.width; spacing: Theme.space(1)
                    CardFlow {
                        width: parent.width; spacing: Theme.space(1)
                        Item {
                            width: pill.autoLabelWidth; height: Theme.control
                            Chip {
                                text: Language.t("settings.theme"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                selected: themeRows.on; accent: Theme.accent
                                onClicked: rp.setLook(card.index, selected ? null : "dark", null)
                            }
                        }
                        DropDown {
                            visible: themeRows.on
                            host: pill
                            label: Language.t("settings.theme"); navId: card.index + "-scheme"
                            options: [["", Language.t("settings.same_theme")]].concat(Catalog.schemes.map(sc => [sc, Catalog.variantsOf(sc)[0]?.spec.name ?? sc]))
                            value: themeRows.scheme
                            onChosen: v => v === "" ? rp.setLook(card.index, themeRows.light ? "light" : "dark", null)
                                                    : rp.setLook(card.index, null, v + "/" + themeRows.variantFor(v, themeRows.light))
                        }
                    }
                    CardFlow {
                        visible: themeRows.on
                        width: parent.width; spacing: Theme.space(1)
                        Text { height: Theme.px(24); width: pill.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.variant"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                        DropDown {
                            host: pill
                            label: Language.t("settings.variant"); navId: card.index + "-variant"
                            options: themeRows.scheme === "" ? [["light", Language.cap(Language.t("settings.mode.light"))], ["dark", Language.cap(Language.t("settings.mode.dark"))]]
                                                            : Catalog.variantsOf(themeRows.scheme).map(v => [v.variant, v.spec.variant ?? v.variant])
                            value: themeRows.variant
                            onChosen: v => themeRows.scheme === "" ? rp.setLook(card.index, v, null) : rp.setLook(card.index, null, themeRows.scheme + "/" + v)
                        }
                    }
                }
                CardFlow {     // the night light, in kelvin
                    width: parent.width; spacing: Theme.space(1)
                    Item {
                        width: pill.autoLabelWidth; height: Theme.control
                        Chip {
                            text: Language.cap(Language.t("settings.night_light")); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                            selected: !!card.r.nightLight; accent: Theme.accent
                            onClicked: rp.change(card.index, "nightLight", selected ? null : 3500)
                        }
                    }
                    SettingsField { onEscaped: pill.focusCard();
                        visible: !!card.r.nightLight
                        value: card.r.nightLight === true ? "4000" : card.r.nightLight ? String(card.r.nightLight) : ""
                        placeholder: "3500"; width: Theme.px(60)
                        accessibleName: Language.cap(Language.t("settings.night_light")) + " (K)"
                        onPicked: t => { if (/^\d+$/.test(t)) rp.change(card.index, "nightLight", parseInt(t)) }
                    }
                    Text { visible: !!card.r.nightLight; height: Theme.px(24); verticalAlignment: Text.AlignVCenter; text: "K"; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                }
                CardFlow {     // the wallpaper: a picture or a folder (on while its field is still empty)
                    id: wallRow
                    property bool on: !!card.r.wallpaper
                    width: parent.width; spacing: Theme.space(1)
                    Item {
                        width: pill.autoLabelWidth; height: Theme.control
                        Chip {
                            text: Language.t("settings.wallpaper"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                            selected: wallRow.on || !!card.r.wallpaper; accent: Theme.accent
                            onClicked: { if (selected) { wallRow.on = false; rp.change(card.index, "wallpaper", null) } else wallRow.on = true }
                        }
                    }
                    SettingsField { onEscaped: pill.focusCard();
                        visible: wallRow.on || !!card.r.wallpaper
                        value: card.r.wallpaper ?? ""; placeholder: Language.t("settings.wallpaper_a_picture_or_folder"); width: Theme.px(300)
                        accessibleName: Language.t("settings.wallpaper")
                        onPicked: t => rp.change(card.index, "wallpaper", t)
                    }
                }
                CardFlow {     // do not disturb
                    width: parent.width; spacing: Theme.space(1)
                    Chip {
                        text: Language.cap(Language.t("settings.do_not_disturb")); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                        selected: card.r.dnd === true; accent: Theme.accent
                        onClicked: rp.change(card.index, "dnd", selected ? null : true)
                    }
                }
                CardFlow {     // a bar mode (only with modes in config.json): which, from a drop-down
                    visible: Object.keys(Modes.modes).length > 0 || !!card.r.mode
                    width: parent.width; spacing: Theme.space(1)
                    Item {
                        width: pill.autoLabelWidth; height: Theme.control
                        Chip {
                            text: Language.t("settings.bar_mode"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                            selected: !!card.r.mode; accent: Theme.accent
                            onClicked: rp.change(card.index, "mode", selected ? null : (Object.keys(Modes.modes)[0] ?? null))
                        }
                    }
                    DropDown {
                        visible: !!card.r.mode
                        host: pill
                        label: Language.t("settings.bar_mode"); navId: card.index + "-mode"
                        options: Object.keys(Modes.modes).concat(card.r.mode && !Modes.modes[card.r.mode] ? [card.r.mode] : []).map(m => [m, m])
                        value: card.r.mode ?? ""
                        onChosen: v => rp.change(card.index, "mode", v)
                    }
                }
                // a command started when it starts (on while its field is still empty), and on its own
                // row: whether it's stopped again when the automation ends
                Column {
                    id: launchRows
                    property bool on: typeof card.r.launch === "string"
                    readonly property bool shown: on || typeof card.r.launch === "string"
                    width: parent.width; spacing: Theme.space(1)
                    CardFlow {
                        width: parent.width; spacing: Theme.space(1)
                        Item {
                            width: pill.autoLabelWidth; height: Theme.control
                            Chip {
                                text: Language.t("settings.launch"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                selected: launchRows.shown; accent: Theme.accent
                                onClicked: {
                                    if (!selected) { launchRows.on = true; return }
                                    launchRows.on = false;
                                    rp.changes(card.index, { launch: null, close: null });
                                }
                            }
                        }
                        SettingsField { onEscaped: pill.focusCard();
                            visible: launchRows.shown
                            value: card.r.launch ?? ""; placeholder: Language.t("settings.launch_a_command"); width: Theme.px(300)
                            accessibleName: Language.t("settings.launch")
                            onPicked: t => rp.change(card.index, "launch", t.trim() === "" ? null : t)
                        }
                    }
                    CardFlow {
                        visible: launchRows.shown
                        width: parent.width; spacing: Theme.space(1)
                        Item { width: pill.autoLabelWidth; height: Theme.control }
                        Chip {
                            text: Language.t("settings.close_when_it_ends"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                            selected: card.r.close === true; accent: Theme.accent
                            onClicked: rp.change(card.index, "close", selected ? null : true)
                        }
                    }
                }
            }
        }
    }
    Chip { toggles: false; x: Theme.px(6); text: "+ " + Language.t("settings.add_an_automation"); accent: Theme.accent; onClicked: rp.add() }
    Gap { visible: rp.anyNight }
    // the night light's exceptions: only with an automation that warms the screen
    CardList {
        visible: rp.anyNight
        width: rp.width; spacing: Theme.space(1.5)
        readonly property var ex: Config.nightLightExceptions
        readonly property var def: Config.defaults.nightLightExceptions ?? ({})
        Label { leftPadding: Theme.space(2); text: Language.t("settings.the_night_light_pauses_for") }
        CardRow {
            x: Theme.px(6); spacing: Theme.space(2)
            SettingsField { onEscaped: pill.focusCard();
                width: rp.width - Theme.px(200)
                value: Array.from(parent.parent.ex.apps ?? parent.parent.def.apps ?? []).join(", ")
                placeholder: Language.t("settings.window_classes_comma_between")
                onPicked: t => {
                    const l = t.split(",").map(x => x.trim()).filter(x => x);
                    Config.setMembers("nightLightExceptions", { apps: JSON.stringify(l) === JSON.stringify(Array.from(parent.parent.def.apps ?? [])) ? null : l });
                }
            }
            Chip {
                text: Language.t("settings.fullscreen_windows"); implicitHeight: Theme.control; pixelSize: Theme.fs("small")
                selected: parent.parent.ex.fullscreen !== false; accent: Theme.accent
                onClicked: Config.setMembers("nightLightExceptions", { fullscreen: selected ? false : null })
            }
        }
    }
}
