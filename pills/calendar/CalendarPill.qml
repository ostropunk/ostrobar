import QtQuick
import Quickshell
import Quickshell.Hyprland
import qs.elements
import qs.pills.calendar


// The date in the clock box, as a pill for any PillBox (Agenda.qml is the backend):
//   hover : month calendar with week numbers (config.json's "dateTime": first day, numbers)
//   click : month navigation + day / week agenda, new events
// Both in one panel under the bar that grows from one into the other (centred under the box).
// Keys in the full view: ←/→ a day · ↑/↓ a week · Home/End the week's first/last day · PgUp/PgDn
// a month · t today · Esc close (or leave the new-event form). With the bar's keyboard navigation the
// days are one stop (and the week numbers one): the same keys move in them, and a screen reader hears
// each day in full ("torsdag 26 november 2026, idag, 2 händelser").
CardPill {
    id: root
    accessibleName: Language.t("calendar.calendar")      // for screen readers
    accessibleValue: Language.cap(loc.toString(clock.date, "dddd d MMMM yyyy"))   // not "2026-11-26" read as numbers
    readonly property var loc: Language.locale     // follows the bar language (Language.qml)

    peekStyle: "panel"; fullStyle: "panel"; panelAlign: "box"
    closeDelay: 450
    // the layers were laid out in these (with the box once inside the card: `shift`)
    readonly property var sizes: [[0, 0], [Theme.card("XS"), Theme.px(290)], [Theme.card("L"), Theme.px(392)]]
    // (as a panel, below the bar: the box isn't inside it, so the layers move up into its room; as a card,
    // opensAs "card", they stay below the box's tabs)
    function shiftFor(m) { return styleFor(m) === "panel" ? Theme.px(20) : 0 }
    readonly property int shift: shiftFor(mode !== 0 ? mode : 1)
    peekWidth: sizes[1][0]; peekHeight: sizes[1][1] - shiftFor(1)
    fullWidth: sizes[2][0]; fullHeight: sizes[2][1] - shiftFor(2)

    tabInset: Theme.px(8)      // the same room on both sides (the clock beside it too)
    tabWidth: Math.ceil(dateText.implicitWidth) + Theme.px(16)

    // the tab: the date. On a side bar with its text off (sideText), a calendar page with the day of the
    // month on it; folded out there, the full date and the next event (nextEvent)
    readonly property bool dayPage: upright && !sideText
    readonly property color tabInk: root.tabHovered || root.mode !== 0 ? Theme.accent : Theme.text
    tab: [
        Glyph {
            id: dateText
            visible: !root.dayPage
            y: Math.round((parent.height - implicitHeight) / 2)
            text: Theme.icon("calendar") + " " + (root.folded ? root.foldText : DateTime.date(clock.date, root.dateTime, root.compact))   // compact: no year
            steadyDigits: !root.folded      // (the same width every day; folded out, an event's title follows)
            color: root.tabInk
            Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
        },
        Glyph {
            id: page
            visible: root.dayPage
            icon: true
            text: Theme.icon("calendarPage")
            // (bigger than an icon: room for two digits inside it, as thick as a compact side bar allows)
            font.pixelSize: Theme.px(22)
            color: root.tabInk
            Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
            // the day, in the page under its top band (the page's lower 3/5: the theme's calendarPage,
            // an empty page, Octicons' calendar), centred by its digits' ink as Badge's count
            FontMetrics { id: pageLine; font: page.font }
            TextMetrics { id: pageInk; font: page.font; text: page.text }
            FontMetrics { id: dayLine; font: day.font }
            TextMetrics { id: dayInk; font: day.font; text: day.text }
            Glyph {
                id: day
                keep: true          // (digits, kept on a side bar: the page's sign)
                readonly property rect ink: dayInk.tightBoundingRect
                readonly property real bodyMid: pageLine.ascent + pageInk.tightBoundingRect.y + pageInk.tightBoundingRect.height * 0.67
                // (a Glyph is as wide as its ink; up and down, a line: its digits' ink from the line's top)
                x: Math.round((page.width - width) / 2)
                y: Math.round(bodyMid - (dayLine.ascent + ink.y + ink.height / 2))
                text: String(clock.date.getDate())
                color: page.color
                font.pixelSize: Theme.px(9); font.bold: true      // (a line's room around the digits inside the frame)
            }
        }
    ]
    // folded out on a side bar: the full date, then the next event from now ("Fri 14:00 Dentist";
    // today's without the day; past a week, its date)
    readonly property string foldText: {
        const parts = [DateTime.date(clock.date, root.dateTime, false)], e = nextEvent;
        if (e) {
            const d = dateOf(e.startDate), days = Math.round((d - Agenda.addDays(clock.date, 0)) / 86400000);
            const when = days === 0 ? "" : days < 7 ? loc.toString(d, "ddd") : DateTime.date(d, root.dateTime, true);
            const title = e.title.length > 40 ? e.title.slice(0, 39) + "…" : e.title;
            parts.push([when, e.allDay ? "" : eventTime(e.startDate, e.startTime), title].filter(t => t).join(" "));
        }
        return parts.join("  ·  ");
    }
    // the first event starting after now, holidays aside: from what Agenda has loaded, if that reaches
    // from today (folding out loads this month's, as the peek does: the same run serves both)
    readonly property var nextEvent: {
        const today = Agenda.key(clock.date), [from, to] = Agenda.loadedRange.split("_");
        if (!from || from > today || to < today) return null;
        const now = clock.date.getTime();
        let best = null, at = Infinity;
        for (const e of Agenda.events) {
            if (!e || e.holiday || e.startDate < today) continue;
            const t = e.allDay ? dateOf(e.startDate).getTime() : timeOf(e.startDate, e.startTime);
            if (t > now && t < at) { best = e; at = t }
        }
        return best;
    }
    onFoldedChanged: if (folded) { const m = weekOf(new Date(clock.date.getFullYear(), clock.date.getMonth(), 1)); Agenda.ensure(m, Agenda.addDays(m, 41), false) }



    // calendar view
    SystemClock { id: clock; precision: SystemClock.Minutes }
    property int viewYear: new Date().getFullYear()
    property int viewMonth: new Date().getMonth()
    property var selected: new Date()
    property bool weekView: false

    // ───────── the day's weather and sun (the agenda's top row; each day's heading in the week) ─────────
    // the weather through Share's "weather" question (the weather pill answers, on the bar or as a
    // background service), asked while the agenda shows; the sun worked out here (Location.sunTimes)
    property string skyQ: ""
    readonly property bool skyShown: mode === 2
    onSkyShownChanged: if (skyShown) skyQ = Share.ask("weather", {})
    readonly property var skyDays: {                // "YYYY-MM-DD" → { condition, min, max }
        const out = {};
        for (const a of Share.answers(skyQ))
            for (const x of (Array.isArray(a.answer?.days) ? a.answer.days : [])) if (x?.date) out[x.date] = x;
        return out;
    }
    readonly property var skyIcons: ({ clear: "weatherClear", partly: "weatherPartlyCloudy", cloudy: "weatherCloudy", fog: "weatherFog",
                                       rain: "weatherRain", sleet: "weatherSleet", snow: "weatherSnow", thunder: "weatherThunder" })
    readonly property var skyWords: ({ clear: Language.t("calendar.clear"), partly: Language.t("calendar.partly_cloudy"), cloudy: Language.t("calendar.cloudy"), fog: Language.t("calendar.fog"),
                                       rain: Language.t("calendar.rain"), sleet: Language.t("calendar.sleet"), snow: Language.t("calendar.snow"), thunder: Language.t("calendar.thunder") })
    // a day's weather and sun: { text (icons), spoken }; "" each when there's nothing to say
    function sky(day) {
        const w = skyDays[Agenda.key(day)], sun = Location.sunTimes(day);
        const t = v => Math.round(v) + "°";
        const parts = [], spoken = [];
        if (w) {
            parts.push(`${Theme.icon(skyIcons[w.condition] ?? "weatherCloudy")} ${t(w.max)} / ${t(w.min)}`);
            spoken.push(Language.t("calendar.to", { condition: skyWords[w.condition] ?? "", low: t(w.min), high: t(w.max) }));
        }
        if (isFinite(sun.rise) && isFinite(sun.set)) {
            parts.push(`${Theme.icon("sunrise")} ${DateTime.time(sun.rise, dateTime)}  ${Theme.icon("sunset")} ${DateTime.time(sun.set, dateTime)}`);
            spoken.push(Language.t("calendar.sunrise_sunset", { sunrise: DateTime.time(sun.rise, dateTime), sunset: DateTime.time(sun.set, dateTime) }));
        }
        return { text: parts.join("  ·  "), spoken: spoken.join(", ") };
    }

    // ───────── new event form ─────────
    property bool addingEvent: false
    property bool evAllDay: false
    property int evStart: 9 * 60      // minutes from midnight
    property int evEnd: 10 * 60
    property string evCalendar: ""
    property string defaultCalendar: ""       // setting: the calendar a new event goes in ("": the first one)
    property int alarmBefore: 15              // setting: an event sent on rings that many minutes before it starts
    // an event as an iCalendar parcel (Share.event), for Send to… (the clock's alarm, the phone): one with
    // a time only (an all-day one has no time to ring at); a repeating one's day gets its own UID
    // (alarm: minutes before the start it rings; left out: alarmBefore)
    // an event as a parcel (Share): its key the event (one of a repeating one: that day's), and what it's
    // for ("leave": the reminder when it's time to go), so sending it again moves what's there
    function eventParcel(ev, alarm, part) {
        if (!ev || ev.allDay || !ev.startTime) return null;
        const start = timeOf(ev.startDate, ev.startTime);
        const end = ev.endTime ? timeOf(ev.endDate || ev.startDate, ev.endTime) : start;
        const uid = ev.repeats ? ev.uid + "-" + ev.startDate : ev.uid;
        return Object.assign(Share.event({ uid: part ? uid + "-" + part : uid, title: ev.title, start: start,
                                           end: Math.max(start, end), location: ev.location, alarm: Math.max(0, alarm ?? alarmBefore) }),
                             { from: "calendar", key: uid + (part ? "|" + part : "") });
    }
    function timeOf(d, t) { const x = dateOf(d); const [h, m] = String(t).split(":").map(Number); x.setHours(h, m, 0, 0); return x.getTime() }
    // an event's "HH:MM" (khal's) as the clock shows times (⚙ → Date and time: 24 or 12 hours)
    function eventTime(d, t) { return t ? DateTime.time(timeOf(d, t), dateTime) : "" }
    function startOf(ev) { return ev && !ev.allDay && ev.startTime ? timeOf(ev.startDate, ev.startTime) : 0 }
    // leave in time: how you go from home to an event's place ("transit", "walk", "bike", "car"): asked
    // of whoever answers "leave-by" (Share.ask: the map, departures)
    property string travelBy: "transit"
    readonly property var travelWords: ({ transit: Language.t("calendar.by_public_transport"), walk: Language.t("calendar.on_foot"), bike: Language.t("calendar.by_bike"), car: Language.t("calendar.by_car") })
    readonly property var travelIcons: ({ transit: "bus", walk: "walk", bike: "bike", car: "car" })
    property string editingUid: ""           // the form changes this event (else it makes a new one)
    // ev: an event to edit (the form filled in from it), else a new one on the selected day
    function openEventForm(ev) {
        buildViews();                       // (the form's fields live in the card's view)
        const now = new Date();
        const mins = t => { const [h, m] = String(t).split(":").map(Number); return h * 60 + m };
        if (ev) {
            selectDay(dateOf(ev.startDate));
            evAllDay = ev.allDay;
            evStart = ev.allDay ? 9 * 60 : mins(ev.startTime);
            evEnd = ev.allDay ? 10 * 60 : mins(ev.endTime);
            evCalendar = ev.cal;
            peek.titleFieldItem.text = ev.title; peek.locationFieldItem.text = ev.location ?? "";
            editingUid = ev.uid;
        } else {
            evStart = Agenda.sameDay(selected, now) ? Math.min(23, now.getHours() + 1) * 60 : 9 * 60;
            evEnd = (evStart + 60) % 1440;
            evAllDay = false;
            const names = Agenda.writableCalendars.map(c => c.name);
            if (!names.includes(evCalendar)) evCalendar = names.includes(defaultCalendar) ? defaultCalendar : (names[0] ?? "");
            peek.titleFieldItem.text = ""; peek.locationFieldItem.text = "";
            editingUid = "";
        }
        Agenda.addError = "";
        weekView = false;
        addingEvent = true;
        peek.titleFieldItem.input.forceActiveFocus();
    }
    function closeEventForm() { addingEvent = false; editingUid = ""; root.takeFocus() }

    // ───────── an event in full (Enter / a click on it in the agenda): over the agenda ─────────
    property var openEvent: null
    property bool confirmDelete: false
    property Item lastEventRow: null          // where it was opened from (the keyboard goes back there)
    property bool showKeys: false             // ?: the keys, over the card
    readonly property bool navRingHidden: showKeys   // (the keyboard's ring would show through)
    function dateOf(k) { const [y, m, d] = String(k).split("-").map(Number); return new Date(y, m - 1, d) }
    function openDetails(ev, row) { openEvent = ev; confirmDelete = false; lastEventRow = row ?? null }
    function closeDetails() { openEvent = null; confirmDelete = false }
    // why it can't be changed here ("" if it can)
    function cantChange(ev) {
        if (!ev) return "-";
        if (ev.repeats) return Language.t("calendar.a_repeating_event_change_it_in");
        if (!Agenda.writableCalendars.some(c => c.name === ev.cal)) return Language.t("calendar.this_calendar_is_read_only");
        if (ev.startDate !== ev.endDate && (ev.allDay || ev.endTime > ev.startTime)) return Language.t("calendar.over_several_days_change_it_in");
        return "";
    }
    function editEvent(ev) {
        const why = cantChange(ev);
        if (why) { say(why); return }
        closeDetails();
        openEventForm(ev);
    }
    function askDelete(ev) {
        const why = cantChange(ev);
        if (why) { say(why); return }
        openDetails(ev, lastEventRow);
        confirmDelete = true;
        say(Language.t("calendar.delete_this_event") + " " + ev.title);
    }
    // the event a key acts on: the open one, else the one the keyboard is on in the agenda
    function eventAtHand() { return openEvent ?? window?.navItem?.calEvent ?? null }
    function say(t) { root.Accessible.announce(t, Accessible.Assertive) }
    // an event in full, for a screen reader
    function eventSpoken(ev) {
        if (!ev) return "";
        const k = ev.startDate;
        const when = Language.cap(loc.toString(dateOf(k), "dddd d MMMM")) + ", "
                   + (ev.allDay ? Language.t("calendar.all_day") : eventTime(ev.startDate, ev.startTime) + "–" + eventTime(ev.endDate, ev.endTime));
        return [ev.title, when, ev.location, ev.cal, ev.repeats ? Language.t("calendar.repeats") : "", plain(ev.description).slice(0, 400)]
               .filter(t => t).join(". ");
    }
    function plain(s) { return String(s ?? "").replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]+>/g, "").replace(/&nbsp;/g, " ").replace(/&amp;/g, "&").trim() }
    // the keys, for ? (shown, and said)
    // (the letters as your keys file has them: keys.json "calendar")
    function keysSaid(...actions) { return actions.map(a => KeyMap.keysOf("calendar", a).join(" ")).join("  ") }
    readonly property var keyList: [
        ["← →", Language.t("calendar.a_day")], ["↑ ↓", Language.t("calendar.a_week")], ["Home End", Language.t("calendar.the_week_s_first_last_day")],
        ["PgUp PgDn  " + keysSaid("calendar.previous", "calendar.next"), Language.t("calendar.a_month_in_week_view_a")],
        [keysSaid("calendar.today"), Language.t("calendar.today")], [keysSaid("calendar.dayView", "calendar.weekView"), Language.t("calendar.day_week_view")],
        [keysSaid("calendar.new"), Language.t("calendar.new_event")], ["Enter", Language.t("calendar.open_the_event")], [keysSaid("calendar.edit"), Language.t("calendar.edit_the_event")],
        [keysSaid("calendar.delete"), Language.t("calendar.delete_the_event")], ["Esc", Language.t("calendar.back")], [keysSaid("calendar.keys"), Language.t("calendar.these_keys")]]
    // the keyboard navigation (Bar.qml): Esc steps back inside the card first
    function navBack() {
        if (showKeys) { showKeys = false; return true }
        if (confirmDelete) { confirmDelete = false; return peek?.eventViewItem ?? false }
        if (openEvent) { closeDetails(); return lastEventRow ?? peek?.agendaListItem ?? false }
        if (addingEvent) { const back = editingUid ? (lastEventRow ?? peek?.agendaListItem) : peek?.gridItem; closeEventForm(); return back ?? false }
        return false;
    }
    // … and where it lands after a key of the card's own changed it
    // (and where it lands entering the full calendar: the day; the hover one starts at its button)
    readonly property var navFocusHint: mode !== 2 || !peek ? null : confirmDelete ? peek.confirmRowItem : openEvent ? peek.eventViewItem : peek.gridItem
    function shiftEventStart(delta) {   // moving the start keeps the duration
        const dur = ((evEnd - evStart) % 1440 + 1440) % 1440;
        evStart = ((evStart + delta) % 1440 + 1440) % 1440;
        evEnd = (evStart + dur) % 1440;
    }
    function hhmm(m) { return String(Math.floor(m / 60)).padStart(2, "0") + ":" + String(m % 60).padStart(2, "0") }     // for khal
    // minutes from midnight as people read them (the clock setting: "18:30" or "6:30 PM")
    function timeText(m) { return DateTime.time(new Date(2000, 0, 1, Math.floor(m / 60), m % 60).getTime(), dateTime) }
    function submitEvent() {
        const title = peek ? peek.titleFieldItem.text.trim() : "";
        if (title === "" || evCalendar === "" || Agenda.adding) return;
        Agenda.addEvent({ calendar: evCalendar, title: title, date: selected, allDay: evAllDay, uid: editingUid || undefined,
                          start: hhmm(evStart), end: hhmm(evEnd), location: peek.locationFieldItem.text.trim() });
    }
    Connections {
        target: Agenda
        function onEventAdded() { root.closeEventForm(); root.closeDetails(); root.loadRange(true) }
        function onEventDeleted() { root.closeDetails(); root.loadRange(true); root.say(Language.t("calendar.deleted")) }
    }
    // the week's first day and week numbers: config.json's "dateTime", or this pill's own
    readonly property int weekStart: DateTime.weekStart(dateTime)
    readonly property bool weekNumbers: DateTime.weekNumbers(dateTime)
    function weekOf(d) { return DateTime.weekStartOf(d, dateTime) }
    readonly property var gridStart: { weekStart; return weekOf(new Date(viewYear, viewMonth, 1)) }
    readonly property int viewKey: viewYear * 12 + viewMonth

    function goToday() {
        const t = new Date();
        viewYear = t.getFullYear(); viewMonth = t.getMonth();
        selected = t;
    }
    function shiftMonth(n) {
        const d = new Date(viewYear, viewMonth + n, 1);
        viewYear = d.getFullYear(); viewMonth = d.getMonth();
        const t = new Date();
        selected = (t.getFullYear() === viewYear && t.getMonth() === viewMonth) ? t : d;
    }
    function selectDay(d) {
        selected = d;
        weekView = false;
        if (d.getMonth() !== viewMonth || d.getFullYear() !== viewYear) { viewYear = d.getFullYear(); viewMonth = d.getMonth() }
    }
    function selectWeek(first) {
        selected = first;
        weekView = true;
    }
    // the keys that move the selected day (or, on the week numbers, week): whether it moved
    function dayKey(k) {
        const d = selected, wk = weekOf(d);
        const inMonth = n => {   // the same day n months on (or the month's last)
            const last = new Date(d.getFullYear(), d.getMonth() + n + 1, 0).getDate();
            return new Date(d.getFullYear(), d.getMonth() + n, Math.min(d.getDate(), last));
        };
        const t = k === Qt.Key_Left ? Agenda.addDays(d, -1) : k === Qt.Key_Right ? Agenda.addDays(d, 1)
                : k === Qt.Key_Up ? Agenda.addDays(d, -7) : k === Qt.Key_Down ? Agenda.addDays(d, 7)
                : k === Qt.Key_Home ? wk : k === Qt.Key_End ? Agenda.addDays(wk, 6)
                : k === Qt.Key_PageUp ? inMonth(-1) : k === Qt.Key_PageDown ? inMonth(1) : null;
        if (!t) return false;
        selectDay(t);
        return true;
    }
    function weekKey(k) {
        if (k !== Qt.Key_Up && k !== Qt.Key_Down) return false;
        selectDay(Agenda.addDays(weekOf(selected), k === Qt.Key_Up ? -7 : 7));
        selectWeek(selected);
        return true;
    }
    // a day as a screen reader says it: the date in full, today, then what's on (holidays, each event
    // with its start), or "Nothing planned"
    function daySpoken(d) {
        const evs = Agenda.eventsOn(d), k = Agenda.key(d);
        const parts = [Language.cap(loc.toString(d, "dddd d MMMM yyyy"))];
        if (Agenda.sameDay(d, clock.date)) parts.push(Language.t("calendar.today"));
        if (!evs.length) parts.push(Language.t("calendar.nothing_planned"));
        for (const e of evs)
            parts.push(e.holiday ? e.title : `${e.allDay ? Language.t("calendar.all_day") : e.startDate === k ? eventTime(e.startDate, e.startTime) : "…"} ${e.title}`);
        return parts.join(", ");
    }
    function loadRange(force) {
        if (mode === 1 || mode === 2) Agenda.ensure(gridStart, Agenda.addDays(gridStart, 41), force);
    }
    onViewKeyChanged: loadRange(false)

    // a fresh look every time the calendar opens from the pill (hover or click), but keep the
    // clicked date when going from the hover view to the full view
    property int lastMode: 0
    onModeChanged: {
        if (lastMode === 0 && mode !== 0) { goToday(); weekView = false }
        if (mode !== 2) addingEvent = false;
        lastMode = mode;
        loadRange(false);
    }
    readonly property bool watching: mode === 1 || mode === 2
    onWatchingChanged: Agenda.watchers += watching ? 1 : -1
    Component.onDestruction: if (watching) Agenda.watchers -= 1

    Connections {   // keybinds (qs ipc call calendar peek / open) → the focused monitor's bar
        target: Agenda
        function onOpenRequested(what) {
            if (!root.here) return;
            if (what === 1) root.hoverOpen = !root.hoverOpen;
            else if (what === 2) { if (root.pinned) root.close(); else root.pin() }
        }
    }
    // the card's keys, much as Google Calendar's (keyList; ? shows them). With the keyboard navigation
    // the arrows are its own and Esc comes through navBack(); these get what it doesn't use
    onKeyPressed: e => {
        const nav = root.window?.navActive ?? false;
        if (e.key === Qt.Key_Escape) { if (root.navBack()) e.accepted = true; return }   // (else Esc closes the card)
        if (root.addingEvent || root.mode !== 2 || (e.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier))) return;
        const ev = root.eventAtHand();
        if (!root.openEvent && root.window?.navItem?.calEvent) root.lastEventRow = root.window.navItem;   // (Esc comes back to it)
        const month = () => Language.cap(root.loc.standaloneMonthName(root.viewMonth, Locale.LongFormat)) + " " + root.viewYear;
        // (the letters: yours in keys.json "calendar", its defaults in CalendarConfig.json "keys")
        if (KeyMap.is(e, "calendar.keys")) {
            root.showKeys = !root.showKeys;
            if (root.showKeys) root.say(Language.t("calendar.keyboard_shortcuts") + ". " + root.keyList.map(p => p[0] + ": " + p[1]).join(". "));
        }
        else if (KeyMap.is(e, "calendar.new")) { if (Agenda.writableCalendars.length) { root.closeDetails(); root.openEventForm() } }
        else if (KeyMap.is(e, "calendar.edit")) { if (ev) root.editEvent(ev) }
        else if (KeyMap.is(e, "calendar.delete")) { if (ev) root.askDelete(ev) }
        else if (KeyMap.is(e, "calendar.dayView")) { root.weekView = false; root.say(Language.t("calendar.day")) }
        else if (KeyMap.is(e, "calendar.weekView")) { root.selectWeek(root.weekOf(root.selected)); root.say(Language.t("calendar.week")) }
        else if (KeyMap.is(e, "calendar.next") || KeyMap.is(e, "calendar.previous")) {
            const s = KeyMap.is(e, "calendar.next") ? 1 : -1;
            if (root.weekView) { root.selectDay(Agenda.addDays(root.weekOf(root.selected), 7 * s)); root.selectWeek(root.selected); root.say(root.daySpoken(root.selected)) }
            else { root.shiftMonth(s); root.say(month() + ". " + root.daySpoken(root.selected)) }
        }
        else if (KeyMap.is(e, "calendar.today")) { root.goToday(); root.say(root.daySpoken(root.selected)) }
        else if (!nav && root.dayKey(e.key)) root.say(root.daySpoken(root.selected))   // (the navigation says its own)
        else return;
        e.accepted = true;
    }

    peekView: Component { Item {
        readonly property Item titleFieldItem: titleField     // (the pill reaches it: CalendarPill's functions)
        readonly property Item locationFieldItem: locationField     // (the pill reaches it: CalendarPill's functions)
        readonly property Item eventViewItem: eventView     // (the pill reaches it: CalendarPill's functions)
        readonly property Item agendaListItem: agendaList     // (the pill reaches it: CalendarPill's functions)
        readonly property Item gridItem: grid     // (the pill reaches it: CalendarPill's functions)
        readonly property Item confirmRowItem: confirmRow     // (the pill reaches it: CalendarPill's functions)
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        // the keyboard (elements/CardNavigation.js): the hover calendar's "open the full calendar" (its
        // background) first, then the month beside the agenda
        readonly property string cardLayout: "list"
        // ?: the keys, over the whole card (? or Esc closes it)
        Rectangle {
            anchors.fill: parent
            z: 50
            visible: root.showKeys && root.mode === 2
            color: Theme.bgSolid
            radius: Theme.radius
            MouseArea { anchors.fill: parent; onClicked: root.showKeys = false }
            Column {
                anchors.centerIn: parent
                spacing: Theme.space(1.5)
                Text {
                    text: Language.t("calendar.keyboard_shortcuts")
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                }
                Grid {
                    columns: 2
                    columnSpacing: Theme.space(4); rowSpacing: Theme.space(1)
                    Repeater {
                        model: root.keyList.reduce((a, p) => a.concat(p), [])
                        delegate: Text {
                            required property string modelData
                            required property int index
                            text: modelData
                            color: index % 2 === 0 ? Theme.accent : Theme.text
                            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: index % 2 === 0
                        }
                    }
                }
            }
        }
        // background click on the hover calendar → open the full view
        MouseArea {
            anchors.fill: parent
            enabled: root.mode === 1
            cursorShape: Qt.PointingHandCursor
            onClicked: root.pin()
            // a screen reader: the month, and what it does (not every number on the card)
            readonly property bool a11ySpeaks: true
            Accessible.role: Accessible.Button
            Accessible.name: Language.cap(root.loc.standaloneMonthName(root.viewMonth, Locale.LongFormat)) + " " + root.viewYear + ", " + Language.t("calendar.open_the_full_calendar")
            Accessible.ignored: !enabled
            readonly property Item navUseGoesTo: grid     // Enter: on to the days (the selected one, today)
        }
        // the layers were laid out with the box inside the card: lift them by `shift`
        Item {
            y: -root.shift
            width: parent.width
            height: parent.height + root.shift


            Item {
                id: calLayer
                width: root.sizes[2][0]; height: root.sizes[2][1]
                opacity: root.mode === 1 || root.mode === 2 ? 1 : 0
                visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: Theme.ms(root.mode === 1 || root.mode === 2 ? 200 : 90) } }
                // the keyboard (elements/CardNavigation.js): the month (its bar and grid), beside it the agenda
                readonly property string cardLayout: "columns"

                // hover title
                Text {
                    y: Theme.px(34)
                    x: Math.round((root.sizes[1][0] - implicitWidth) / 2)
                    opacity: root.mode === 1 ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: Theme.ms(150) } }
                    text: Language.cap(root.loc.standaloneMonthName(root.viewMonth, Locale.LongFormat)) + " " + root.viewYear
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.px(14); font.bold: true
                }
                Item {   // the month: its bar, then the grid (placed by hand: the wrapper changes nothing on screen)
                    readonly property string cardLayout: "list"
                    width: parent.width; height: parent.height
                    // full view: month navigation
                    Item {
                        x: Theme.px(18); y: Theme.px(34)
                        width: grid.width; height: Theme.px(28)
                        opacity: root.mode === 2 ? 1 : 0
                        visible: opacity > 0
                        Behavior on opacity { NumberAnimation { duration: Theme.ms(180) } }
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: Language.cap(root.loc.standaloneMonthName(root.viewMonth, Locale.LongFormat)) + " " + root.viewYear
                            color: Theme.text
                            font.family: Theme.font; font.pixelSize: Theme.px(17); font.bold: true
                        }
                        CardRow {
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Theme.space(1)
                            IconButton { hint: Language.t("calendar.previous_month"); icon: Theme.icon("chevronLeft"); size: Theme.px(28); iconSize: Theme.px(11); onClicked: root.shiftMonth(-1) }
                            Chip { text: Language.t("calendar.today_2"); toggles: false; anchors.verticalCenter: parent.verticalCenter; onClicked: root.goToday() }
                            IconButton { hint: Language.t("calendar.next_month"); icon: Theme.icon("chevronRight"); size: Theme.px(28); iconSize: Theme.px(11); onClicked: root.shiftMonth(1) }
                        }
                    }

                    Item {
                        id: grid
                        // the keyboard (elements/CardNavigation.js): the week numbers, then the days; from outside onto the days
                        readonly property string cardLayout: "row"
                        readonly property Item cardEnter: dayCol
                        readonly property bool big: root.mode === 2
                        property real cellW: big ? Theme.px(44) : Theme.px(34)
                        property real cellH: big ? Theme.px(46) : Theme.px(30)
                        property real wkW: !root.weekNumbers ? 0 : big ? 36 : 30
                        Behavior on cellW { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
                        Behavior on cellH { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
                        Behavior on wkW   { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
                        width: Math.round(wkW + 7 * cellW)
                        height: Theme.px(22) + 6 * cellH
                        x: big ? Theme.px(18) : Math.round((root.sizes[1][0] - width) / 2)
                        y: big ? Theme.px(74) : Theme.px(60)
                        Behavior on x { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }
                        Behavior on y { NumberAnimation { duration: Theme.anim; easing.type: Easing.OutCubic } }

                        WheelArea {   // scroll the grid → change month (on top; clicks pass through)
                            anchors.fill: parent
                            z: 10
                            enabled: root.mode === 1 || root.mode === 2
                            onStep: dir => root.shiftMonth(-dir)
                        }

                        // weekday header: wk, then the days from the week's first
                        Row {
                            height: Theme.px(22)
                            Text {
                                width: grid.wkW; height: Theme.px(22)
                                visible: root.weekNumbers
                                horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                                text: Language.t("calendar.wk"); color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            }
                            Repeater {
                                model: [0, 1, 2, 3, 4, 5, 6].map(i => (root.weekStart + i) % 7)
                                delegate: Text {
                                    required property int modelData
                                    width: grid.cellW; height: Theme.px(22)
                                    horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                                    text: Language.cap(root.loc.dayName(modelData, Locale.ShortFormat).slice(0, 2))
                                    color: modelData === 0 ? Theme.red : Theme.textDim
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                            }
                        }

                        Column {   // the week numbers (and a week's highlight in week view)
                            id: weekCol
                            y: Theme.px(22)
                            Repeater {
                                model: 6
                                delegate: Item {
                                    id: weekRow
                                    required property int index
                                    readonly property var first: Agenda.addDays(root.gridStart, index * 7)   // the week's first day
                                    readonly property bool weekSelected: root.mode === 2 && root.weekView
                                        && Agenda.sameDay(root.weekOf(root.selected), first)
                                    width: grid.width; height: grid.cellH

                                    Rectangle {   // whole-week highlight in week view
                                        anchors.fill: parent
                                        radius: Theme.px(8)
                                        color: Theme.bgRaised
                                        visible: weekRow.weekSelected
                                    }
                                    Text {   // the week number (click → week agenda)
                                        readonly property bool a11ySpeaks: true
                                        Accessible.role: Accessible.Button
                                        Accessible.name: Language.t("calendar.week_2", { week: text })
                                        Accessible.ignored: !visible
                                        width: grid.wkW; height: parent.height
                                        visible: root.weekNumbers
                                        horizontalAlignment: Text.AlignHCenter
                                        // big cells put the day number at the top, so line up with that
                                        verticalAlignment: grid.big ? Text.AlignTop : Text.AlignVCenter
                                        topPadding: grid.big ? Theme.px(9) : 0
                                        text: DateTime.weekNumber(weekRow.first, root.dateTime)
                                        color: weekRow.weekSelected ? Theme.highlight : wkMa.containsMouse ? Theme.text : Theme.textFaint
                                        font.family: Theme.font; font.pixelSize: grid.big ? Theme.px(12) : Theme.px(10); font.bold: weekRow.weekSelected
                                        MouseArea {
                                            id: wkMa
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: { root.selectWeek(weekRow.first); root.pin() }
                                            // the bar's keyboard navigation: the week numbers are one stop, ↑/↓ move
                                            readonly property var navGroup: weekCol
                                            readonly property bool navGroupHere: Agenda.sameDay(weekRow.first, root.weekOf(root.selected))
                                            function navOwnKey(k) { return root.weekKey(k) }
                                            readonly property Item navUseGoesTo: root.mode === 2 ? agendaList : null
                                        }
                                    }
                                }
                            }
                        }
                        Column {   // the days, a week to a row (over the week numbers' column, in the same place)
                            id: dayCol
                            y: Theme.px(22)
                            Repeater {
                                model: 6
                                delegate: Item {
                                    id: weekRow
                                    required property int index
                                    readonly property var first: Agenda.addDays(root.gridStart, index * 7)   // the week's first day
                                    width: grid.width; height: grid.cellH
                                    Repeater {
                                        model: 7
                                        delegate: Rectangle {
                                            id: cell
                                            required property int index
                                            readonly property var date: Agenda.addDays(weekRow.first, index)
                                            readonly property bool inMonth: date.getMonth() === root.viewMonth
                                            readonly property bool isToday: Agenda.sameDay(date, clock.date)
                                            readonly property bool isSelected: root.mode === 2 && !root.weekView && Agenda.sameDay(date, root.selected)
                                            readonly property var dayEvents: { Agenda.byDay; return Agenda.eventsOn(date) }
                                            readonly property bool redDay: date.getDay() === 0 || dayEvents.some(e => e.holiday)
                                            readonly property bool a11ySpeaks: true
                                            Accessible.role: Accessible.Button
                                            Accessible.name: { cell.dayEvents; return root.daySpoken(cell.date) }
                                            Accessible.ignored: !visible
                                            x: Math.round(grid.wkW + index * grid.cellW)
                                            width: Math.round(grid.cellW) - 2; height: Math.round(grid.cellH) - 2
                                            y: Theme.px(1)
                                            radius: Theme.px(7)
                                            color: cell.isToday ? Theme.highlight
                                                 : cell.isSelected ? Theme.border
                                                 : cma.containsMouse ? Theme.bgHigh : "transparent"
                                            border.width: cell.isSelected && cell.isToday ? 2 : 0
                                            border.color: Theme.text

                                            Text {
                                                x: Math.round((cell.width - implicitWidth) / 2)
                                                y: grid.big ? Theme.px(6) : Math.round((cell.height - implicitHeight) / 2) - 1
                                                text: cell.date.getDate()
                                                color: cell.isToday ? Theme.textOnAccent
                                                     : !cell.inMonth ? Theme.bgSelect
                                                     : cell.redDay ? Theme.red : Theme.text
                                                // a holiday (not a Sunday, which its column tells): underlined too, not only red
                                                font.underline: cell.inMonth && cell.date.getDay() !== 0 && cell.dayEvents.some(e => e.holiday)
                                                font.family: Theme.font
                                                font.pixelSize: grid.big ? Theme.px(14) : Theme.px(12)
                                                font.bold: cell.isToday || cell.isSelected
                                            }
                                            // event dots (one per calendar, max 4)
                                            Row {
                                                readonly property var cals: [...new Set(cell.dayEvents.map(e => e.color))].slice(0, 4)
                                                visible: cals.length > 0
                                                spacing: Theme.space(0.5)
                                                x: Math.round((cell.width - width) / 2)
                                                y: cell.height - (grid.big ? Theme.px(11) : Theme.px(6))
                                                Repeater {
                                                    model: parent.cals
                                                    delegate: Rectangle {
                                                        required property string modelData
                                                        width: grid.big ? Theme.px(5) : Theme.px(3); height: width; radius: width / 2
                                                        color: cell.isToday ? Theme.textOnAccent : modelData
                                                        opacity: cell.inMonth ? 1 : 0.4
                                                    }
                                                }
                                            }
                                            MouseArea {
                                                id: cma
                                                anchors.fill: parent
                                                hoverEnabled: true
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: { root.selectDay(cell.date); root.pin() }
                                                // the bar's keyboard navigation: the days are one stop, the arrows… move the day
                                                readonly property var navGroup: grid
                                                readonly property bool navGroupHere: Agenda.sameDay(cell.date, root.selected)
                                                function navOwnKey(k) { return root.dayKey(k) }
                                                // Enter: on to its agenda (or the new event's form)
                                                readonly property Item navUseGoesTo: root.mode !== 2 ? null : root.addingEvent ? eventForm : agendaList
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                // ───── agenda pane (full view) ─────
                Rectangle { x: Theme.px(380); y: Theme.px(34); width: Theme.px(1); height: root.sizes[2][1] - Theme.px(52); color: Theme.bgHigh; opacity: root.mode === 2 ? 1 : 0 }
                Item {
                    id: agendaPane
                    // the keyboard: the Day / Week buttons, then the agenda (or an event, or the form over it)
                    readonly property string cardLayout: "list"
                    x: Theme.px(398); y: Theme.px(34)
                    width: root.sizes[2][0] - x - Theme.px(18)
                    height: root.sizes[2][1] - y - Theme.px(16)
                    opacity: root.mode === 2 ? 1 : 0
                    visible: opacity > 0
                    Behavior on opacity { NumberAnimation { duration: Theme.ms(root.mode === 2 ? 220 : 80) } }

                    readonly property var weekStart: root.weekOf(root.selected)
                    Text {
                        id: agendaTitle
                        anchors.verticalCenter: dayWeek.verticalCenter
                        width: parent.width - dayWeek.width - Theme.px(8)
                        elide: Text.ElideRight
                        text: root.addingEvent ? Language.t(root.editingUid ? "calendar.edit_event" : "calendar.new_event", { day: root.loc.toString(root.selected, "ddd d MMM") })
                            : root.weekView
                            ? (root.weekNumbers ? Language.t("calendar.week_2", { week: DateTime.weekNumber(agendaPane.weekStart, root.dateTime) }) + "  ·  " : "")
                              + `${agendaPane.weekStart.getDate()} ${root.loc.monthName(agendaPane.weekStart.getMonth(), Locale.ShortFormat)} – `
                              + `${Agenda.addDays(agendaPane.weekStart, 6).getDate()} ${root.loc.monthName(Agenda.addDays(agendaPane.weekStart, 6).getMonth(), Locale.ShortFormat)}`
                            : Language.cap(root.loc.toString(root.selected, "dddd d MMMM"))
                        color: Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.px(15); font.bold: true
                    }
                    CardRow {
                        id: dayWeek
                        anchors.right: parent.right
                        spacing: Theme.space(1)
                        Chip { toggles: false;   // new event on the selected day
                            text: root.addingEvent ? Theme.icon("close") : "+"
                            accessibleName: root.addingEvent ? Language.t("calendar.cancel") : Language.t("calendar.new_event_2")
                            selected: root.addingEvent
                            padding: Theme.space(3)
                            visible: Agenda.writableCalendars.length > 0
                            onClicked: root.addingEvent ? root.closeEventForm() : root.openEventForm()
                        }
                        Chip { text: Language.t("calendar.day");  selected: !root.weekView; onClicked: root.weekView = false }
                        Chip { text: Language.t("calendar.week"); selected: root.weekView;  onClicked: root.weekView = true }
                    }

                    // ───── an event in full (covers the agenda list): Enter / a click on it ─────
                    Rectangle {
                        id: eventView
                        readonly property var ev: root.openEvent
                        y: Theme.px(38)
                        width: parent.width
                        height: parent.height - y
                        z: 4
                        color: Theme.bgSolid
                        visible: ev !== null && !root.addingEvent
                        readonly property string cardLayout: "list"     // what it is, then its buttons
                        readonly property string why: root.cantChange(ev)
                        // its place, once found (Agenda.findPlace: asked when an event with a location is opened)
                        readonly property var placeState: visible && ev?.location ? Agenda.places[String(ev.location).trim()] : undefined
                        readonly property var place: visible && ev?.location ? Agenda.placeOf(ev.location) : null
                        onVisibleChanged: if (visible && ev?.location) Agenda.findPlace(ev.location)
                        onEvChanged: { sentTo = []; if (visible && ev?.location) Agenda.findPlace(ev.location) }
                        // leave in time: home set, the place found and not home, the event still ahead
                        readonly property real start: root.startOf(ev)
                        readonly property bool wantsTrip: place !== null && Location.home !== null && start > Date.now()
                                                          && !Location.isHome(place.lat, place.lon)
                        readonly property var leaveAsk: wantsTrip && visible
                            ? { to: Share.geo(place.lat, place.lon).data, arrive: start, modes: [root.travelBy],
                                from: Share.geo(Location.home.lat, Location.home.lon).data } : null
                        property string leaveQ: ""
                        onLeaveAskChanged: leaveQ = leaveAsk ? Share.ask("leave-by", leaveAsk) : ""
                        // the ways the answers give, latest leaving first: [{ mode, leave, duration, label, by }]
                        readonly property var ways: {
                            const out = [];
                            for (const a of Share.answers(leaveQ))
                                for (const w of [].concat(a.answer)) if (w && w.leave > Date.now()) out.push(Object.assign({ by: a.label }, w));
                            return out.sort((x, y) => y.leave - x.leave).slice(0, 3);
                        }
                        readonly property bool finding: leaveQ !== "" && Share.waiting(leaveQ)
                        property var sentTo: []         // where this event was sent while it's open (labels)
                        // what a receipt says ("Alarm 07:40"), else the receiver's name; sent twice: named once
                        function noteSent(receipt, to) {
                            if (!receipt?.ok) return;
                            const name = receipt.info || (Share.targets("text/calendar").find(t => t.id === to)?.label ?? to);
                            if (!sentTo.includes(name)) sentTo = sentTo.concat([name]);
                        }

                        Flickable {   // what it is (a long description scrolls)
                            id: evInfo
                            width: parent.width
                            height: evButtons.y - Theme.space(2)
                            contentHeight: evCol.height
                            clip: true
                            boundsBehavior: Flickable.StopAtBounds
                            Column {
                                id: evCol
                                width: parent.width
                                spacing: Theme.space(1.5)
                                // the keyboard's first stop: a screen reader hears all of it
                                readonly property bool navStop: eventView.visible
                                readonly property bool a11ySpeaks: true
                                Accessible.role: Accessible.StaticText
                                Accessible.name: root.eventSpoken(eventView.ev)
                                Accessible.ignored: !visible
                                function navOwnKey(k) { return k === Qt.Key_Left ? (root.closeDetails(), root.lastEventRow ?? agendaList) : false }
                                Row {
                                    spacing: Theme.space(2)
                                    width: parent.width
                                    Rectangle { width: Theme.px(4); height: evTitle.height; radius: Theme.px(2); color: eventView.ev?.color ?? Theme.text }
                                    Text {
                                        id: evTitle
                                        width: parent.width - Theme.px(4) - parent.spacing
                                        text: eventView.ev?.title ?? ""
                                        wrapMode: Text.WordWrap
                                        color: Theme.text
                                        font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                                    }
                                }
                                Text {
                                    width: parent.width
                                    wrapMode: Text.WordWrap
                                    text: !eventView.ev ? "" : Language.cap(root.loc.toString(root.dateOf(eventView.ev.startDate), "dddd d MMMM yyyy"))
                                          + "  ·  " + (eventView.ev.allDay ? Language.t("calendar.all_day") : root.eventTime(eventView.ev.startDate, eventView.ev.startTime) + "–" + root.eventTime(eventView.ev.endDate, eventView.ev.endTime))
                                          + (eventView.ev.repeats ? "  ·  " + Theme.icon("repeat") + " " + Language.t("calendar.repeats") : "")
                                    color: Theme.textSoft
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                }
                                Item {   // where it is (your home is set on the map, ⌂)
                                    width: parent.width
                                    height: evPlace.height
                                    visible: evPlace.text !== ""
                                    Text {
                                        id: evPlace
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: parent.width
                                        wrapMode: Text.WordWrap
                                        text: eventView.ev?.location ? Theme.icon("location") + "  " + eventView.ev.location
                                              + (eventView.placeState === "…" ? "  ·  " + Language.t("calendar.finding_the_place")
                                                 : eventView.placeState === false ? "  ·  " + Language.t("calendar.not_found_on_the_map") : "") : ""
                                        color: Theme.textSoft
                                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                    }
                                }
                                Repeater {   // leave in time: when to go from home to be there at the start (one line a way)
                                    model: eventView.ways
                                    Text {
                                        required property var modelData
                                        width: evCol.width
                                        wrapMode: Text.WordWrap
                                        text: Theme.icon(root.travelIcons[modelData.mode] ?? "walk") + "  "
                                              + Language.t("calendar.leave_home_at", { time: DateTime.time(modelData.leave, root.dateTime), minutes: Language.t("calendar.minutes", { count: Math.max(1, Math.round(modelData.duration / 60)) }), mode: root.travelWords[modelData.mode] ?? "" })
                                              + (modelData.label ? ", " + modelData.label : "")
                                        color: Theme.textSoft
                                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                    }
                                }
                                Text {   // asking, or nobody had a way
                                    width: parent.width
                                    visible: eventView.leaveQ !== "" && eventView.ways.length === 0 && text !== ""
                                    wrapMode: Text.WordWrap
                                    text: Theme.icon(root.travelIcons[root.travelBy] ?? "walk") + "  "
                                          + (eventView.finding ? Language.t("calendar.finding_the_way_from_home")
                                             : Share.answers(eventView.leaveQ).length ? Language.t("calendar.no_way_there_in_time_from") : "")
                                    color: Theme.textSoft
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                }
                                SendTo {   // a reminder when it's time to leave (the latest way): an alarm, the phone
                                    from: "calendar"
                                    width: parent.width
                                    label: Language.t("calendar.reminder_then")
                                    except: "calendar.add"
                                    parcel: eventView.ways.length ? root.eventParcel(eventView.ev, (eventView.start - eventView.ways[0].leave) / 60000, "leave") : null
                                    onSent: (receipt, to) => eventView.noteSent(receipt, to)
                                }
                                SendTo {   // the place: to the map, a trip there, the phone
                                    from: "calendar"
                                    width: parent.width
                                    label: Language.t("calendar.place_to")
                                    parcel: eventView.place ? Share.geo(eventView.place.lat, eventView.place.lon, eventView.place.name) : null
                                }
                                SendTo {   // the event: an alarm before it, onto the phone (not back into the calendar)
                                    from: "calendar"
                                    id: eventSend
                                    width: parent.width
                                    label: Language.t("calendar.event_to")
                                    except: "calendar.add"
                                    parcel: eventView.visible ? root.eventParcel(eventView.ev) : null
                                    onSent: (receipt, to) => eventView.noteSent(receipt, to)
                                }
                                Text {
                                    width: parent.width
                                    visible: eventView.sentTo.length > 0
                                    wrapMode: Text.WordWrap
                                    text: Theme.icon("check") + "  " + Language.t("calendar.sent_to", { sent_to: eventView.sentTo.join(", ") })
                                    color: Theme.textDim
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                                Text {
                                    width: parent.width
                                    text: eventView.ev?.cal ?? ""
                                    color: Theme.textDim
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                                Text {
                                    width: parent.width
                                    visible: text !== ""
                                    topPadding: Theme.space(1)
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                    text: root.plain(eventView.ev?.description)
                                    color: Theme.text
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                    lineHeight: 1.2
                                }
                            }
                            WheelArea { anchors.fill: parent; onStep: dir => evInfo.contentY = Math.max(0, Math.min(evInfo.contentHeight - evInfo.height, evInfo.contentY - dir * Theme.px(40))) }
                        }

                        // Back · Edit · Delete (asks first); why not, for one that can't be changed here
                        Item {
                            id: evButtons
                            width: parent.width
                            height: Theme.px(32)
                            y: parent.height - height
                            Text {
                                anchors.verticalCenter: parent.verticalCenter
                                width: parent.width - btnRow.width - Theme.space(2)
                                elide: Text.ElideRight
                                text: Agenda.deleting ? Language.t("calendar.deleting") : Agenda.deleteError || (eventView.why !== "-" ? eventView.why : "")
                                color: Agenda.deleteError ? Theme.error : Theme.textDim
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            CardRow {
                                id: btnRow
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: Theme.space(1)
                                visible: !root.confirmDelete
                                Chip {
                                    text: Language.t("calendar.back_2"); toggles: false
                                    onClicked: root.closeDetails()
                                    readonly property Item navUseGoesTo: root.lastEventRow ?? agendaList
                                }
                                Chip {
                                    text: Language.t("calendar.edit"); toggles: false
                                    visible: eventView.why === ""
                                    onClicked: root.editEvent(eventView.ev)
                                }
                                Chip {
                                    text: Language.t("calendar.delete"); toggles: false
                                    visible: eventView.why === "" && !Agenda.deleting
                                    onClicked: root.askDelete(eventView.ev)
                                    readonly property Item navUseGoesTo: confirmRow
                                }
                            }
                            CardRow {
                                id: confirmRow
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: Theme.space(1)
                                visible: root.confirmDelete
                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: Language.t("calendar.delete_this_event")
                                    color: Theme.text
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
                                }
                                Chip {
                                    text: Language.t("calendar.keep"); toggles: false
                                    onClicked: root.confirmDelete = false
                                    readonly property Item navUseGoesTo: evCol
                                }
                                Chip {
                                    text: Language.t("calendar.delete"); toggles: false
                                    accent: Theme.error
                                    selected: true
                                    onClicked: { root.confirmDelete = false; Agenda.deleteEvent(eventView.ev.uid) }
                                    readonly property Item navUseGoesTo: evCol
                                }
                            }
                        }
                    }

                    // ───── new event form (covers the agenda list) ─────
                    Rectangle {
                        id: eventForm
                        y: Theme.px(38)
                        width: parent.width
                        height: parent.height - y
                        z: 5
                        color: Theme.bgSolid      // covers the month, even on a see-through card
                        visible: root.addingEvent
                        readonly property string cardLayout: "list"     // title, time, calendar, location, save

                        component Field: Rectangle {
                            id: field
                            property alias text: input.text
                            property alias input: input
                            property string placeholder
                            signal accepted
                            height: Theme.px(34); radius: Theme.px(8)
                            color: Theme.bgRaised
                            border.width: Theme.px(1)
                            border.color: input.activeFocus ? Theme.accent : Theme.border
                            TextInput {
                                id: input
                                Accessible.name: field.placeholder
                                Accessible.ignored: !visible
                                x: Theme.px(10)
                                width: parent.width - Theme.px(20)
                                anchors.verticalCenter: parent.verticalCenter
                                clip: true
                                color: Theme.text
                                selectionColor: Theme.bgSelect
                                font.family: Theme.font; font.pixelSize: Theme.px(14)
                                onAccepted: field.accepted()
                            }
                            Text {
                                x: Theme.px(10)
                                anchors.verticalCenter: parent.verticalCenter
                                visible: input.text === "" && !input.preeditText
                                text: field.placeholder
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.px(14)
                            }
                        }
                        // HH:MM you scroll: hours ±1 h, minutes ±5 min
                        component TimeBox: Rectangle {
                            id: tbox
                            property int minutes: 0
                            property string spoken          // for screen readers: calendar.starts_at / calendar.ends_at
                            signal nudged(int delta)
                            width: tRow.implicitWidth + Theme.px(16); height: Theme.px(32); radius: Theme.px(8)
                            color: Theme.bgRaised
                            border.width: Theme.px(1); border.color: Theme.border
                            Row {
                                id: tRow
                                anchors.centerIn: parent
                                Text {
                                    id: hText
                                    function navAdjust(d) { tbox.nudged(d * 60) }   // ←/→ with the keyboard (Bar.qml)
                                    readonly property bool a11ySpeaks: true
                                    Accessible.role: Accessible.SpinBox
                                    Accessible.name: Language.t(tbox.spoken, { time: root.timeText(tbox.minutes) }) + ", " + Language.t("calendar.hours")
                                    Accessible.ignored: !visible
                                    text: DateTime.hourOnFace(Math.floor(tbox.minutes / 60), root.dateTime)
                                    color: hW.containsMouse ? Theme.accent : Theme.text
                                    font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                                    WheelArea { id: hW; anchors.fill: parent; hoverEnabled: true; onStep: dir => tbox.nudged(dir * 60) }
                                }
                                Text { text: ":"; color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true }
                                Text {
                                    function navAdjust(d) { tbox.nudged(d * 5) }
                                    readonly property bool a11ySpeaks: true
                                    Accessible.role: Accessible.SpinBox
                                    Accessible.name: Language.t(tbox.spoken, { time: root.timeText(tbox.minutes) }) + ", " + Language.t("calendar.minutes_2")
                                    Accessible.ignored: !visible
                                    text: String(tbox.minutes % 60).padStart(2, "0")
                                    color: mW.containsMouse ? Theme.accent : Theme.text
                                    font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                                    WheelArea { id: mW; anchors.fill: parent; hoverEnabled: true; onStep: dir => tbox.nudged(dir * 5) }
                                }
                                Text {     // AM/PM on a 12-hour clock (its hours box changes it)
                                    readonly property string ap: DateTime.amPm(Math.floor(tbox.minutes / 60), root.dateTime)
                                    visible: ap !== ""
                                    Accessible.ignored: true
                                    text: " " + ap
                                    color: Theme.textSoft
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                    anchors.baseline: hText.baseline
                                }
                            }
                        }

                        Field {
                            id: titleField
                            y: 0
                            width: parent.width
                            placeholder: Language.t("calendar.title")
                            onAccepted: root.submitEvent()
                        }

                        CardRow {
                            id: timeRow2
                            y: Theme.px(46)
                            spacing: Theme.space(2)
                            Chip {
                                anchors.verticalCenter: parent.verticalCenter
                                text: Language.t("calendar.all_day")
                                selected: root.evAllDay
                                onClicked: root.evAllDay = !root.evAllDay
                            }
                            TimeBox {
                                visible: !root.evAllDay
                                minutes: root.evStart
                                spoken: "calendar.starts_at"
                                onNudged: delta => root.shiftEventStart(delta)
                            }
                            Text {
                                visible: !root.evAllDay
                                anchors.verticalCenter: parent.verticalCenter
                                text: "–"; color: Theme.textDim
                                font.family: Theme.font; font.pixelSize: Theme.fs("title")
                            }
                            TimeBox {
                                visible: !root.evAllDay
                                minutes: root.evEnd
                                spoken: "calendar.ends_at"
                                onNudged: delta => root.evEnd = ((root.evEnd + delta) % 1440 + 1440) % 1440
                            }
                            Text {
                                visible: !root.evAllDay
                                anchors.verticalCenter: parent.verticalCenter
                                text: Language.t("calendar.scroll_or")
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            }
                        }

                        CardFlow {
                            id: calFlow
                            y: Theme.px(92)
                            visible: root.editingUid === ""     // an event changed stays in its calendar
                            height: visible ? implicitHeight : 0
                            width: parent.width
                            spacing: Theme.space(1)
                            Repeater {
                                model: Agenda.writableCalendars
                                delegate: Chip {
                                    required property var modelData
                                    text: modelData.name
                                    dot: modelData.color
                                    padding: Theme.space(2)
                                    selected: root.evCalendar === modelData.name
                                    accent: modelData.color
                                    onClicked: root.evCalendar = modelData.name
                                }
                            }
                        }

                        Field {
                            id: locationField
                            y: calFlow.y + calFlow.height + Theme.px(10)
                            width: parent.width
                            placeholder: Language.t("calendar.location_optional")
                            onAccepted: root.submitEvent()
                        }

                        CardRow {
                            y: locationField.y + Theme.px(46)
                            anchors.right: parent.right
                            spacing: Theme.space(2)
                            Text {
                                anchors.verticalCenter: parent.verticalCenter
                                text: Agenda.adding ? Language.t("calendar.saving") : Agenda.addError
                                color: Agenda.adding ? Theme.textDim : Theme.error
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            Chip {
                                anchors.verticalCenter: parent.verticalCenter
                                text: Language.t("calendar.cancel_2")
                                toggles: false
                                onClicked: root.closeEventForm()
                            }
                            IconButton { hint: Language.t("calendar.save");
                                icon: Theme.icon("check")
                                primary: titleField.text.trim() !== ""
                                fg: Theme.textFaint
                                size: Theme.px(36); iconSize: Theme.px(14)
                                onClicked: root.submitEvent()
                            }
                        }
                    }

                    // status / setup messages
                    Text {
                        y: Theme.px(52)
                        width: parent.width
                        visible: text !== ""
                        wrapMode: Text.WordWrap
                        textFormat: Text.StyledText
                        color: Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                        lineHeight: 1.25
                        text: Agenda.status === "nokhal"
                            ? Language.t("calendar.khal_isn_t_installed") + "<br><br><font color='" + Theme.accent + "'>sudo pacman -S khal vdirsyncer</font>"
                            : Agenda.status === "error" ? Language.t("calendar.couldn_t_read_the_calendars_from") + "<br>" + Language.t("calendar.try_in_a_terminal", { font: "<font color='" + Theme.accent + "'>khal list</font>" })
                            : ""
                    }

                    ListView {
                        id: agendaList
                        readonly property string cardLayout: "list"
                        y: Theme.px(42)
                        width: parent.width
                        height: parent.height - y - (errLine.visible ? Theme.px(22) : 0)
                        visible: Agenda.status === "ok" && !root.addingEvent && !root.openEvent   // (the form / an event cover it: the keyboard mustn't stop on it)
                        clip: true
                        spacing: Theme.space(0.5)
                        boundsBehavior: Flickable.StopAtBounds
                        model: {
                            Agenda.byDay;   // dependency
                            const items = [];
                            if (root.weekView) {
                                for (let i = 0; i < 7; i++) {
                                    const d = Agenda.addDays(agendaPane.weekStart, i);
                                    items.push({ type: "day", day: d });
                                    const evs = Agenda.eventsOn(d);
                                    if (evs.length === 0) items.push({ type: "none", day: d });
                                    evs.forEach(e => items.push({ type: "event", ev: e, day: d }));
                                }
                            } else {
                                const evs = Agenda.eventsOn(root.selected);
                                items.push({ type: "sky", day: root.selected });
                                if (evs.length === 0) items.push({ type: "empty", day: root.selected });
                                evs.forEach(e => items.push({ type: "event", ev: e, day: root.selected }));
                            }
                            return items;
                        }
                        delegate: Item {
                            id: item
                            required property var modelData
                            readonly property var ev: modelData.ev
                            readonly property string dayKey: Agenda.key(modelData.day)
                            width: agendaList.width - Theme.px(6)
                            height: modelData.type === "event" ? Theme.px(44) : modelData.type === "day" ? Theme.px(30) : modelData.type === "none" || modelData.type === "sky" ? Theme.px(22) : Theme.px(60)
                            readonly property var skyNow: modelData.type === "sky" || modelData.type === "day" ? root.sky(modelData.day) : null

                            // the day's weather and sun (day view: a row of its own; week view: beside the heading)
                            Text {
                                visible: item.skyNow !== null && text !== ""
                                x: item.modelData.type === "sky" ? Theme.px(12) : 0
                                y: item.modelData.type === "sky" ? Theme.px(2) : Theme.px(11)
                                width: parent.width - x
                                horizontalAlignment: item.modelData.type === "day" ? Text.AlignRight : Text.AlignLeft
                                elide: Text.ElideRight
                                text: item.skyNow?.text ?? ""
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                Accessible.role: Accessible.StaticText
                                Accessible.name: item.skyNow?.spoken ?? ""
                                Accessible.ignored: !visible
                            }

                            // week view: day heading (click → that day)
                            Text {
                                visible: item.modelData.type === "day"
                                y: Theme.px(10)
                                text: Language.cap(root.loc.toString(item.modelData.day, "dddd d MMM"))
                                color: Agenda.sameDay(item.modelData.day, clock.date) ? Theme.highlight : Theme.textSoft
                                font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
                                readonly property bool a11ySpeaks: true
                                Accessible.role: Accessible.Button
                                Accessible.name: visible ? root.daySpoken(item.modelData.day) : ""
                                Accessible.ignored: !visible
                                MouseArea {
                                    anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: root.selectDay(item.modelData.day)
                                    function navOwnKey(k) { return k === Qt.Key_Left ? weekCol : false }   // ←: back to the week number
                                }
                            }
                            Text {
                                visible: item.modelData.type === "none"
                                x: Theme.px(12); y: Theme.px(3)
                                text: "—"
                                color: Theme.bgSelect
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            Text {
                                visible: item.modelData.type === "empty"
                                y: Theme.px(20)
                                width: parent.width
                                horizontalAlignment: Text.AlignHCenter
                                text: Language.t("calendar.nothing_planned") + "  " + Theme.icon("moon")
                                // the keyboard stops here, a screen reader says it
                                readonly property bool navStop: visible
                                function navOwnKey(k) { return k === Qt.Key_Left ? grid : false }
                                readonly property bool a11ySpeaks: true
                                Accessible.role: Accessible.StaticText
                                Accessible.name: Language.t("calendar.nothing_planned")
                                Accessible.ignored: !visible
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                            }

                            // an event
                            Rectangle {
                                visible: item.modelData.type === "event"
                                anchors.fill: parent
                                radius: Theme.px(8)
                                color: eMa.containsMouse ? Theme.bgRaised : "transparent"
                                // the keyboard stops on it, a screen reader says it: time, what, where
                                readonly property bool a11ySpeaks: true
                                Accessible.role: Accessible.ListItem
                                Accessible.name: !visible || !item.ev ? "" : [evTime.text, item.ev.title, item.ev.location].filter(t => t).join(", ")
                                Accessible.ignored: !visible
                                MouseArea {
                                    id: eMa; anchors.fill: parent; hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: { root.openDetails(item.ev, eMa); root.pin() }   // in full, over the agenda
                                    readonly property var calEvent: item.ev           // (the event e / Delete act on)
                                    readonly property Item navUseGoesTo: eventView
                                    function navOwnKey(k) { return k === Qt.Key_Left ? grid : false }   // ←: back to the day in the grid
                                }

                                Rectangle {
                                    x: Theme.px(6); y: Theme.px(8)
                                    width: Theme.px(3); height: parent.height - Theme.px(16); radius: Theme.px(2)
                                    color: item.ev?.color ?? Theme.text
                                }
                                Text {
                                    id: evTime
                                    x: Theme.px(18); y: Theme.px(7)
                                    width: Theme.px(92)
                                    text: {
                                        const e = item.ev;
                                        if (!e) return "";
                                        if (e.allDay) return Language.t("calendar.all_day");
                                        const s = e.startDate === item.dayKey ? root.eventTime(e.startDate, e.startTime) : "…";
                                        const t = e.endDate === item.dayKey ? root.eventTime(e.endDate, e.endTime) : "…";
                                        return s + "–" + t;
                                    }
                                    color: Theme.textSoft
                                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                                }
                                Text {
                                    x: Theme.px(112); y: Theme.px(6)
                                    width: parent.width - x - Theme.px(8)
                                    elide: Text.ElideRight
                                    text: item.ev?.title ?? ""
                                    color: Theme.text
                                    font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                                }
                                Text {
                                    x: Theme.px(112); y: Theme.px(24)
                                    width: parent.width - x - Theme.px(8)
                                    elide: Text.ElideRight
                                    text: item.ev ? (item.ev.location ? Theme.icon("location") + " " + item.ev.location + "  ·  " : "") + item.ev.cal : ""
                                    color: Theme.textFaint
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                            }
                        }
                    }
                    Text {
                        id: errLine
                        anchors.bottom: parent.bottom
                        visible: Agenda.status === "ok" && Agenda.errors.length > 0
                        width: parent.width; elide: Text.ElideRight
                        text: Theme.icon("warning") + "  " + Language.t("calendar.couldn_t_load", { errors: Agenda.errors.join(", ") })
                        color: Theme.orange
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }
        }
    } }
}
