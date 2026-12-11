pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// Automations: things that happen by themselves, by the clock, the sun, the weather or your calendar:
// config.json's "automations" (examples there, commented out). Each has a time and conditions, and
// sets any of:
//   { "from": "sunset", "to": "sunrise", "variant": "dark" }      the current scheme's dark variant
//   { "from": "22:00", "to": "06:30", "theme": "nord/dark" }       a whole theme
//   { "from": "23:00", "to": "07:00", "dnd": true }                do not disturb (who takes "do-not-disturb": the notification pill)
//   { "from": "sunset", "to": "sunrise", "nightLight": 3500 }      a warmer screen, in kelvin (hyprsunset)
//   { "weather": "snow", "wallpaper": "~/Pictures/snow/" }            a wallpaper (a file, or a folder)
//   { "from": "22:00", "to": "07:00", "set": { "brightness": 30, "map-scheme": "dark" } }
//        sent through Share to whoever takes it (the brightness pill, the map; Share.settable lists
//        the types), taken back when its time ends
//   { "from": "09:00", "to": "17:00", "mode": "work" }               a bar mode (config.json "modes") while it
//        holds; a mode's own windows win over it, one set by hand holds until the next start or end
//   { "app": "steam", "launch": "discord", "close": true }          starts a command when the automation
//        does, each automation its own (not only the first's); "close": true stops it again when the
//        automation ends (launchFor)
// Besides its time and its days ("repeat"), an automation can ask for the "weather" (clear, partly, cloudy, fog, rain,
// sleet, snow, thunder: Share's "weather" question, which the weather pill answers, on the bar or kept
// for its services (config.json "services"); without it a weather automation never holds),
// each a word or a list, a "forecast" (the same words: now, or the forecast says it within the next
// "within" hours, 1–12, default 3: { "forecast": "rain", "within": 2 }), a "temperature" in °C
// ({ "below": 0 }, { "above": 25 }, or both: between; the same answer's "temp", tempHolds), and an "event": true while an
// event is on in the calendar, or words found in the event's title or its calendar's name ("meeting",
// ["standup", "Work"]; Share's "events" question), and an "app": while a window of it is open, anywhere (window
// classes as case-insensitive patterns, a word or a list, as a mode's "apps": "steam", "^steam_app_"). An automation without "from" / "to" holds all day
// while its conditions do (with "event": while the event is on).
// "repeat": which days, as a calendar's recurring event (repeatsOn), else every day:
//   { "every": "week", "days": ["mon", "fri"] }       Mondays and Fridays
//   { "every": "day", "interval": 2, "start": "2026-12-01" }    every other day from then
//   { "every": "month" } / "year": on the day of "start" ("days": [1, 15] for a month's dates)
//   { "every": "year", "between": ["12-01", "02-28"] }   every winter: from one day of the year to
//        another, both counted, over the new year when the second comes first (no "season": this)
//   "start" / "until": "YYYY-MM-DD", the first and the last day (until: inclusive)
// A time over midnight belongs to the day it starts.
// "from" / "to": "HH:MM", "sunrise" or "sunset" (at the bar's place, Location.qml, worked out here, no
// network), with an offset if you like: "sunset-00:30", "sunrise+01:00" (timeParts). An automation
// whose "to" is before its "from" goes over midnight. Each setting takes the first automation that
// names it and whose time it is.
//
// The theme: an automation switches when its time starts (or the bar starts, or wakes from suspend,
// inside an automation's time it hasn't applied yet), like `ipc call theme set`; no automation's time →
// it stays. Do not disturb and the night light are also set back (off, normal) when the time ends. A
// change by hand (the ⚙ card, the bell, ipc, a keybind) holds until the next start or end: which
// automation was last applied is kept (Theme.automationStamp, automations.json), across restarts too
// (an automation is known by its place in the list and when it started, so editing the automations
// applies the one whose time it is again).
// The night light has no switch by hand: it's set again at every start of the bar (hyprsunset
// forgets it when it restarts). It pauses (normal colours) while a window where colours matter is
// on screen: config.json's "nightLightExceptions" (below), or by hand: `ipc call automations pause`.
// config.json's "automationsOn": false turns the automations off without deleting them; the ⚙ card
// shows that switch when there are some.
Singleton {
    id: root

    readonly property var automations: (Config.automations ?? []).filter(r => r && typeof r === "object")
    readonly property bool available: automations.length > 0
    readonly property bool on: available && Config.automationsOn
    // the automation whose time it is for each setting: { index, automation, start, end } (ms), or null
    property var current: null      // the theme
    property var dndAutomation: null
    property var nightAutomation: null
    // for the ⚙ card: what the automations say now ("dark until 07:12 · do not disturb until 07:00"), or ""
    readonly property string status: [
        current ? `${current.automation.variant ? variantWord(current.automation.variant) : current.automation.theme} ${Language.t("bar.until", { time: DateTime.time(current.end) })}` : "",
        dndAutomation && dndAutomation.automation.dnd ? `${Language.t("bar.do_not_disturb")} ${Language.t("bar.until", { time: DateTime.time(dndAutomation.end) })}` : "",
        nightAutomation && kelvin(nightAutomation.automation.nightLight)
            ? `${Language.t("bar.night_light")} ${nightPause ? Language.t("bar.paused", { reason: nightPause === "by hand" ? Language.t("bar.by_hand") : nightPause }) : Language.t("bar.until", { time: DateTime.time(nightAutomation.end) })}` : ""
    ].concat(Object.keys(setAutomations).filter(t => setAutomations[t]).map(t =>      // "set": "brightness 40 % until 07:00"
        `${setWords(t, setAutomations[t].automation.set[t])} ${Language.t("bar.until", { time: DateTime.time(setAutomations[t].end) })}`))
     .filter(s => s !== "").join(" · ")
    // "light" / "dark" in the bar's language (bar.variant.*); anything else as it's written
    function variantWord(v) { return v === "light" ? Language.t("bar.variant.light") : v === "dark" ? Language.t("bar.variant.dark") : v }
    function setWords(type, v) {
        if (type === "brightness") return Language.t("bar.brightness", { percent: v });
        if (type === "map-scheme") return Language.t("bar.the_map", { scheme: v === "auto" ? Language.t("bar.auto") : variantWord(String(v)) });
        return `${type} ${v}`;
    }

    // turned on or off in the ⚙ card: on applies the automations whose time it is right away
    function setOn(value) {
        Config.setValue("automationsOn", value);
        if (value) { Theme.automationStamp = ""; state.dndStamp = ""; nightStamp = "" }
        later.restart()
    }

    // the bar's place (elements/Location.qml), for the sun
    readonly property real lat: Location.lat
    readonly property real lon: Location.lon

    // sunrise and sunset (ms) on the day of `day` at the bar's place: Location.sunTimes
    function sunTimes(day) { return Location.sunTimes(day) }
    // an automation's "from" / "to" read: "HH:MM", or "sunrise" / "sunset" with an offset if you like,
    // "+01:30" / "-00:30" (and the shorter "+90m" / "-1h"). → { at: "time" | "sunrise" | "sunset",
    // time: "HH:MM" (for "time"), offset: minutes (for the sun, + after, - before) }, or null if it
    // can't be read. timeSpec makes the text again ("sunset-00:30"); the ⚙ card uses both.
    function timeParts(spec) {
        const m = /^\s*(?:(sunrise|sunset)|(\d{1,2}):(\d{2}))\s*(?:([+-])\s*(?:(\d{1,2}):(\d{2})|(\d+)\s*([mh]?)))?\s*$/.exec(String(spec ?? ""));
        if (!m) return null;
        if (m[2] !== undefined && (+m[2] > 23 || +m[3] > 59)) return null;
        let offset = 0;
        if (m[4]) {
            if (m[5] !== undefined && +m[6] > 59) return null;
            offset = (m[4] === "-" ? -1 : 1) * (m[5] !== undefined ? +m[5] * 60 + +m[6] : +m[7] * (m[8] === "h" ? 60 : 1));
        }
        if (m[1]) return { at: m[1], time: "", offset: offset };
        const hm = String(+m[2]).padStart(2, "0") + ":" + m[3];
        if (offset) {           // a clock time with an offset: the time it comes to
            const t = ((+m[2] * 60 + +m[3] + offset) % 1440 + 1440) % 1440;
            return { at: "time", time: String(Math.floor(t / 60)).padStart(2, "0") + ":" + String(t % 60).padStart(2, "0"), offset: 0 };
        }
        return { at: "time", time: hm, offset: 0 };
    }
    function timeSpec(p) {
        if (!p) return "";
        if (p.at === "time") return p.time;
        const o = Math.round(p.offset || 0), a = Math.abs(o);
        return p.at + (o ? (o < 0 ? "-" : "+") + String(Math.floor(a / 60)).padStart(2, "0") + ":" + String(a % 60).padStart(2, "0") : "");
    }
    // an automation's "from" / "to" on the day of `day` → ms, or NaN (and logged once) if it can't be read
    function at(spec, day) {
        const p = timeParts(spec);
        if (!p) { warnOnce(`"${spec}" isn't a time: "HH:MM", "sunrise" or "sunset", maybe with "+01:00" / "-00:30"`); return NaN }
        if (p.at === "time") return new Date(day.getFullYear(), day.getMonth(), day.getDate(), +p.time.slice(0, 2), +p.time.slice(3)).getTime();
        return sunTimes(day)[p.at === "sunrise" ? "rise" : "set"] + p.offset * 60000;
    }
    // ── repeat ──
    readonly property var weekdays: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
    readonly property var everies: ["day", "week", "month", "year"]
    function weekdayOf(d) { return weekdays[(d.getDay() + 6) % 7] }
    // "YYYY-MM-DD" → a Date at midnight, or null (not a date: "2026-02-30" too)
    function dateOf(s) {
        const m = /^\s*(\d{4})-(\d{1,2})-(\d{1,2})\s*$/.exec(String(s ?? ""));
        if (!m) return null;
        const d = new Date(+m[1], +m[2] - 1, +m[3]);
        return d.getMonth() === +m[2] - 1 && d.getDate() === +m[3] ? d : null;
    }
    function dateText(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    // does an automation's "repeat" take this day? (none: every day)
    function repeatsOn(rep, day) {
        if (rep === undefined || rep === null) return true;
        if (typeof rep !== "object" || Array.isArray(rep)) { warnOnce(`"repeat" is an object: { "every": "week", "days": ["mon"] }`); return false }
        const every = String(rep.every ?? "day").toLowerCase();
        if (!everies.includes(every)) { warnOnce(`"${rep.every}" isn't a repeat: ${everies.join(", ")}`); return false }
        const n = Math.max(1, Math.round(Number(rep.interval) || 1));
        const d = new Date(day.getFullYear(), day.getMonth(), day.getDate());
        const start = dateOf(rep.start), until = dateOf(rep.until);
        if (rep.start !== undefined && !start) { warnOnce(`"${rep.start}" isn't a date: "YYYY-MM-DD"`); return false }
        if (rep.until !== undefined && !until) { warnOnce(`"${rep.until}" isn't a date: "YYYY-MM-DD"`); return false }
        if (start && d < start) return false;
        if (until && d > until) return false;
        const from = start ?? new Date(2024, 0, 1);         // (without a start: counted from a Monday, the 1st)
        const everyNth = k => ((k % n) + n) % n === 0;
        const days = rep.days === undefined ? null : (Array.isArray(rep.days) ? rep.days : [rep.days]);
        switch (every) {
        case "day":
            return everyNth(Math.round((d - from) / 86400000));     // (round: a day with a clock change)
        case "week": {
            const want = days ? days.map(x => String(x).toLowerCase().slice(0, 3)) : [start ? weekdayOf(start) : weekdayOf(d)];
            for (const x of want) if (!weekdays.includes(x)) warnOnce(`"${x}" isn't a weekday: ${weekdays.join(", ")}`);
            if (!want.includes(weekdayOf(d))) return false;
            const monday = x => new Date(x.getFullYear(), x.getMonth(), x.getDate() - (x.getDay() + 6) % 7);
            return everyNth(Math.round((monday(d) - monday(from)) / (7 * 86400000)));
        }
        case "month": {
            const dates = days ? days.map(Number) : [from.getDate()];
            return dates.includes(d.getDate()) && everyNth((d.getFullYear() - from.getFullYear()) * 12 + d.getMonth() - from.getMonth());
        }
        default: {      // year: the day of "start", or "between" two days of the year
            if (rep.between !== undefined) {
                const md = x => { const m = /^\s*(\d{1,2})-(\d{1,2})\s*$/.exec(String(x ?? "")); return m && +m[1] >= 1 && +m[1] <= 12 && +m[2] >= 1 && +m[2] <= 31 ? +m[1] * 100 + +m[2] : null };
                const b = Array.isArray(rep.between) && rep.between.length === 2 ? rep.between.map(md) : [null];
                if (b.includes(null)) { warnOnce(`"between" is two days of the year: ["12-01", "02-28"] (MM-DD)`); return false }
                const now = (d.getMonth() + 1) * 100 + d.getDate();
                const over = b[0] > b[1];       // (over the new year: the range started the year before)
                if (over ? now < b[0] && now > b[1] : now < b[0] || now > b[1]) return false;
                return everyNth((over && now <= b[1] ? d.getFullYear() - 1 : d.getFullYear()) - from.getFullYear());
            }
            return d.getMonth() === from.getMonth() && d.getDate() === from.getDate() && everyNth(d.getFullYear() - from.getFullYear());
        }
        }
    }
    // the first automation that sets something `sets` says yes to and whose time it is at `now` (ms):
    // { index, automation, start, end }, or null
    function find(now, sets) {
        const today = new Date(now);
        const shift = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
        for (let i = 0; i < automations.length; i++) {
            const r = automations[i];
            if (!sets(r)) continue;
            const cond = conditions(r, today);
            if (cond === null) continue;
            if (r.from === undefined && r.to === undefined) {     // no time: all day, while the conditions hold
                if (!repeatsOn(r.repeat, today)) continue;
                const day = shift(today, 0), e = eventFor(r, now);
                return { index: i, automation: r, start: e ? e.start : day.getTime(), end: e ? e.end : shift(day, 1).getTime(), cond };
            }
            // today's time, and yesterday's when it runs over midnight
            for (const d of [0, -1]) {
                const day = shift(today, d);
                if (!repeatsOn(r.repeat, day)) continue;           // (the day its time starts)
                const start = at(r.from, day);
                let end = at(r.to, day);
                if (!isFinite(start) || !isFinite(end)) break;
                if (end <= start) end = at(r.to, shift(day, 1));
                if (now >= start && now < end) { const e = eventFor(r, now); return { index: i, automation: r, start, end: e ? Math.min(end, e.end) : end, cond } }
            }
        }
        return null;
    }
    // an automation's "nightLight" → kelvin, 0 = off (true = 4000 K; 1000–20000)
    function kelvin(v) {
        if (v === true) return 4000;
        if (typeof v !== "number" || v <= 0) return 0;
        return Math.max(1000, Math.min(20000, Math.round(v)));
    }
    // what a setting's automations say now → a stamp: the automation and when it started, or "-" (no automation's time)
    function stampOf(c) { return c ? `${c.index}@${Math.round(c.start / 60000)}${c.cond ? ":" + c.cond : ""}` : "-" }

    // ── conditions besides the time ──
    readonly property var weathers: ["clear", "partly", "cloudy", "fog", "rain", "sleet", "snow", "thunder"]
    // the weather now: Share's "weather" question (the weather pill answers it, on the bar or kept for its
    // services: config.json "services"), asked only while an automation asks for the weather; asked again once
    // Share's answer is 15 min old. What's known stays while a new answer is coming.
    property string weatherNow: ""
    property var weatherHours: []       // the forecast: [{ at: ms, condition }]
    property real tempNow: NaN          // °C now (the same answer's "temp"), NaN: not known
    property string weatherQ: ""
    function weatherRead() {
        if (!automations.some(r => r.weather !== undefined || r.forecast !== undefined || r.temperature !== undefined)) { weatherQ = ""; weatherNow = ""; weatherHours = []; tempNow = NaN; return }
        weatherQ = Share.ask("weather", {});
        weatherHeard();
    }
    function weatherHeard() {
        if (!weatherQ) return;
        const a = Share.answers(weatherQ).find(x => x.answer?.condition);
        if (a) { weatherNow = a.answer.condition; weatherHours = Array.isArray(a.answer.hours) ? a.answer.hours : []; tempNow = typeof a.answer.temp === "number" ? a.answer.temp : NaN }
        else if (!Share.waiting(weatherQ)) { weatherNow = ""; weatherHours = []; tempNow = NaN }     // nobody answers: no weather
    }
    // an automation's "temperature" ({ below, above } in °C, either or both) at `temp` °C: holds?
    // (not known: no)
    function tempHolds(t, temp) {
        if (!t || typeof t !== "object" || Array.isArray(t) || typeof t.below !== "number" && typeof t.above !== "number") {
            warnOnce(`"temperature" is { "below": 0 } or { "above": 25 } (°C), or both`); return false;
        }
        if (!isFinite(temp)) return false;
        return (typeof t.below !== "number" || temp < t.below) && (typeof t.above !== "number" || temp > t.above);
    }
    // an automation's "forecast" (words, as "weather"): now or within its "within" hours (1–12, default 3): the
    // first of them the weather says in that time, or "" (none, or no forecast)
    function forecastFor(r, now, words) {
        if (words.includes(weatherNow)) return weatherNow;
        const within = Math.max(1, Math.min(12, Number(r.within ?? 3) || 3)) * 3600000;
        const h = weatherHours.find(x => x.at >= now - 3600000 && x.at <= now + within && words.includes(x.condition));
        return h ? h.condition : "";
    }
    // ── an automation's "event": true (any event with a time), or words ("meeting", ["standup", "Work"]) found in
    // an event's title or its calendar's name: the automation holds while such an event is on. Share's "events"
    // question for today (the calendar pill answers it, on the bar or as a background service; kept 15
    // min, so an event added holds within that), asked only while an automation asks for events. An all-day
    // event counts only when the automation names it ("event": words), never for true. ──
    property var eventsToday: []
    property string eventsQ: ""
    function eventsRead(now) {
        if (!automations.some(r => r.event !== undefined && r.event !== false)) { eventsQ = ""; eventsToday = []; return }
        const d = new Date(now), from = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
        eventsQ = Share.ask("events", { from: from, to: from + 86400000 });
        eventsHeard();
    }
    function eventsHeard() {
        if (!eventsQ) return;
        const a = Share.answers(eventsQ).find(x => Array.isArray(x.answer));
        if (a) eventsToday = a.answer;
        else if (!Share.waiting(eventsQ)) eventsToday = [];      // nobody answers: no events
    }
    // the event an automation's "event" holds for at `now` (ms), the one ending last; or null
    function eventFor(r, now) {
        if (r.event === undefined || r.event === false) return null;
        const words = r.event === true ? null
            : (Array.isArray(r.event) ? r.event : [r.event]).map(w => String(w).toLowerCase()).filter(w => w);
        let best = null;
        for (const e of eventsToday) {
            if (!(e.start <= now && now < e.end)) continue;
            if (words === null ? e.allDay
                : !words.some(w => String(e.title).toLowerCase().includes(w) || String(e.calendar).toLowerCase() === w)) continue;
            if (!best || e.end > best.end) best = e;
        }
        return best;
    }
    // an automation's conditions besides its time and days: "" when it asks for none, what holds
    // ("snow|temperature") when they hold, null when they don't
    function conditions(r, day) {
        const list = (v, known, what) => {
            const l = (Array.isArray(v) ? v : [v]).map(x => String(x).toLowerCase());
            for (const x of l) if (!known.includes(x)) warnOnce(`"${x}" isn't a ${what}: ${known.join(", ")}`);
            return l;
        };
        const parts = [];
        if (r.season !== undefined) {          // (gone: a year's days instead)
            warnOnce(`"season" is gone: "repeat": { "every": "year", "between": ["12-01", "02-28"] } (an automation with it never holds)`);
            return null;
        }
        if (r.weather !== undefined) {
            if (!list(r.weather, weathers, "weather").includes(weatherNow)) return null;
            parts.push(weatherNow);
        }
        if (r.temperature !== undefined) {
            if (!tempHolds(r.temperature, tempNow)) return null;
            parts.push("temperature");          // (not the degrees: a degree more isn't a new start)
        }
        if (r.forecast !== undefined) {
            const f = forecastFor(r, day.getTime(), list(r.forecast, weathers, "weather"));
            if (!f) return null;
            parts.push("forecast:" + f);
        }
        if (r.event !== undefined && r.event !== false) {
            const e = eventFor(r, day.getTime());
            if (!e) return null;
            parts.push("event@" + Math.round(e.start / 60000));     // (a new event: a new start, sent again)
        }
        if (r.app !== undefined) {
            const since = appsSince[appKey(r.app)];
            if (!since) return null;
            parts.push("app@" + Math.round(since / 60000));     // (opened again: a new start)
        }
        if ((r.from === undefined) !== (r.to === undefined)) { warnOnce(`an automation has "${r.from === undefined ? "to" : "from"}" without "${r.from === undefined ? "from" : "to"}"`); return null }
        return parts.join("|");
    }

    // ── an automation's "app": window classes (patterns) one of whose windows is open ──
    function appKey(v) { return JSON.stringify(Array.isArray(v) ? v.map(String) : [String(v)]) }
    // does a window of `v` show among `classes` (the open windows' classes)?
    function appHolds(v, classes) {
        const list = (Array.isArray(v) ? v : [v]).map(String).filter(x => x);
        if (!list.length) { warnOnce(`"app" is a window class, or a list of them: "steam", ["^steam_app_", "gamescope"]`); return false }
        for (const p of list) {
            let re;
            try { re = new RegExp(p, "i") } catch (e) { warnOnce(`"app": "${p}" isn't a pattern`); continue }
            if (classes.some(c => re.test(c))) return true;
        }
        return false;
    }
    // appKey → when its windows were first seen open (ms), while they are: kept in automations.json, so a
    // restart of the bar isn't a new start (its "launch" not started again)
    readonly property var appsSince: state.appsSince ?? ({})
    readonly property bool wantsApps: on && automations.some(r => r.app !== undefined)
    function appsKeep(o) { if (stateRead && JSON.stringify(o) !== JSON.stringify(appsSince)) state.appsSince = o }
    // the open windows' classes, read with hyprctl (Hyprland.toplevels is empty for a moment after the bar
    // starts: the app would seem closed, its "launch" stopped and started again)
    function appsRead() {
        if (!stateRead) return;
        if (!wantsApps) { appsKeep({}); return }
        if (!appWindows.running) appWindows.running = true;
    }
    Process {
        id: appWindows
        command: ["hyprctl", "-j", "clients"]
        stdout: StdioCollector {
            onStreamFinished: {
                if (!root.wantsApps) return;
                let classes;
                try { classes = JSON.parse(text).map(c => c.class || c.initialClass || "").filter(c => c) }
                catch (e) { console.warn("automations: reading the windows:", e); return }
                const out = {}, now = Date.now();
                for (const r of root.automations)
                    if (r.app !== undefined) {
                        const k = root.appKey(r.app);
                        if (!(k in out) && root.appHolds(r.app, classes)) out[k] = root.appsSince[k] ?? now;
                    }
                if (JSON.stringify(out) === JSON.stringify(root.appsSince)) return;
                root.appsKeep(out);
                later.restart();
            }
        }
    }
    // windows come and go: look again (only while an automation asks for an app)
    Connections {
        target: Hyprland
        enabled: root.wantsApps
        function onRawEvent(event) { if (event.name === "openwindow" || event.name === "closewindow") later.restart() }
    }

    function check() {
        if (!on) {
            current = null; dndAutomation = null; nightAutomation = null; wallAutomation = null; Theme.automationWallpaper = "";
            modeAutomation = null; Modes.byAutomation = ""; modeStamp = "";
            nightBack();                // off: the screen back to normal
            if (stateRead) { setBack(); launchBack() }   // and what "set" set, taken back; what "launch" started with "close", stopped
            appsKeep({});
            return;
        }
        weatherRead();
        const now = Date.now();
        eventsRead(now);
        appsRead();
        automations.forEach((r, i) => {
            if (!r.variant && !r.theme && r.dnd === undefined && r.nightLight === undefined && r.wallpaper === undefined && !r.set && !r.launch && !r.mode)
                warnOnce(`automation ${i + 1} sets none of "variant", "theme", "dnd", "nightLight", "wallpaper", "set", "launch", "mode"`);
        });
        checkTheme(now);
        checkDnd(now);
        checkSet(now);
        checkNight(now);
        checkWallpaper(now);
        checkLaunch(now);
        checkMode(now);
    }

    // ── "mode": a bar mode (config.json "modes") while the automation holds: Modes.byAutomation. The
    // mode's own windows win over it (a game during a work mode). A mode set by hand (its key, ipc)
    // holds until the next automation with a mode starts or ends: then the hand's goes. ──
    property var modeAutomation: null
    property string modeStamp: ""       // in memory: at a start of the bar, nothing set by hand to undo
    function checkMode(now) {
        if (!automations.some(r => r.mode !== undefined)) { modeAutomation = null; Modes.byAutomation = ""; modeStamp = ""; return }
        modeAutomation = find(now, r => typeof r.mode === "string" && r.mode !== "");
        const name = modeAutomation ? modeAutomation.automation.mode : "";
        if (name && !Modes.modes[name]) warnOnce(`"mode": "${name}" isn't one of config.json's "modes" (${Object.keys(Modes.modes).join(", ") || "none"})`);
        Modes.byAutomation = name;
        const stamp = stampOf(modeAutomation);
        if (stamp === modeStamp) return;
        if (modeStamp !== "" && Modes.forced !== "") { Modes.forced = ""; console.log("automations: the mode set by hand gives way") }
        if (modeStamp !== "" || name) console.log(`automations: mode ${name || "none"}`);
        modeStamp = stamp;
    }

    // ── "launch": a command (sh -c) started when the automation's time starts: once, not again at a
    // restart of the bar inside it. Every automation with one starts its own. It runs in a user systemd
    // unit of its own (systemd-run), so "close": true can stop it, and what it started, when the
    // automation ends or the automations are turned off, after a restart of the bar too. An app that hands
    // its window to one already running (a browser) leaves nothing in the unit to stop. ──
    // the automation's unit for a launch at `now` (ms): a name systemd takes, a new one each time (one
    // left running without "close" doesn't stand in the way of the next)
    function launchUnit(i, now) { return `ostrobar-automation-${i + 1}-${Math.round(now / 1000)}` }
    // what to do for automation r (c: find's answer for it now, or null; its stamp) after what was launched
    // last (was: { stamp, unit, close }, or undefined: never looked): { stop: a unit or "", start }, or
    // null: nothing new
    function launchFor(r, c, was, stamp) {
        if (was === undefined && stamp === "-") return { stop: "", start: false };     // (first look, outside its time: nothing)
        if (was && was.stamp === stamp) return null;
        return { stop: was && was.close && was.unit ? was.unit : "",
                 start: c !== null && typeof r?.launch === "string" && r.launch.trim() !== "" };
    }
    function holding(i, now) {          // find's answer for automation i alone
        const c = find(now, r => r === automations[i]);
        return c && c.index === i ? c : null;
    }
    function checkLaunch(now) {
        if (!stateRead) return;
        const kept = state.launches ?? {};
        const keys = new Set(Object.keys(kept));
        automations.forEach((r, i) => { if (r.launch !== undefined) keys.add(String(i)) });
        const out = Object.assign({}, kept);
        let changed = false;
        for (const k of keys) {
            const i = +k, r = automations[i];
            const c = r && r.launch !== undefined ? holding(i, now) : null;
            const stamp = stampOf(c), d = launchFor(r, c, kept[k], stamp);
            if (!d) continue;
            if (d.stop) { Quickshell.execDetached(["systemctl", "--user", "stop", d.stop]); console.log(`automations: stopped ${d.stop}`) }
            if (d.start) {
                const unit = launchUnit(i, now);
                Quickshell.execDetached(["systemd-run", "--user", "--quiet", "--collect", `--unit=${unit}`, "--", "sh", "-c", r.launch]);
                console.log(`automation ${i + 1}: launched ${unit}`);
                out[k] = { stamp: stamp, unit: unit, close: r.close === true };
            } else if (r && r.launch !== undefined) out[k] = { stamp: stamp, unit: "", close: false };
            else delete out[k];
            changed = true;
        }
        if (changed) state.launches = out;
    }
    // the automations turned off: what they started with "close" is stopped
    function launchBack() {
        const kept = state.launches ?? {};
        if (!Object.keys(kept).length) return;
        for (const k of Object.keys(kept))
            if (kept[k]?.close && kept[k].unit) Quickshell.execDetached(["systemctl", "--user", "stop", kept[k].unit]);
        state.launches = ({});
    }

    // ── the wallpaper: the automation's picture while its time and conditions hold, else the theme's own
    // (theming/apply.py, config.json "wallpaper"). Theme.automationWallpaper carries it to apply.py. ──
    property var wallAutomation: null
    function checkWallpaper(now) {
        if (!automations.some(r => r.wallpaper !== undefined)) { wallAutomation = null; Theme.automationWallpaper = ""; return }
        wallAutomation = find(now, r => typeof r.wallpaper === "string" && r.wallpaper !== "");
        Theme.automationWallpaper = wallAutomation ? wallAutomation.automation.wallpaper : "";
    }

    // ── the theme: a new automation applies once, then a switch by hand holds ──
    function checkTheme(now) {
        current = find(now, r => r.variant || r.theme);
        if (!current) return;
        const stamp = stampOf(current);
        if (stamp === Theme.automationStamp) return;
        const r = current.automation;
        let did;
        if (r.theme) { Theme.setTheme(r.theme); did = r.theme }
        else did = Theme.toVariant(r.variant);
        if (did === "") return;         // the scheme's variants not read yet: next time
        if (!did.includes("/")) console.log(`automation ${current.index + 1}: ${did}`);
        Theme.automationStamp = stamp;
    }

    // ── do not disturb: on when an automation's time starts, off when it ends (sent through Share as
    // "do-not-disturb" to whoever takes it: the notification pill, on the bar or kept for its services;
    // without one, nothing) ──
    function checkDnd(now) {
        if (!automations.some(r => r.dnd !== undefined)) { dndAutomation = null; return }
        dndAutomation = find(now, r => r.dnd !== undefined);
        const stamp = stampOf(dndAutomation);
        if (!stateRead || stamp === state.dndStamp) return;
        // the first time, outside every automation's time: nothing to undo, a DND set by hand stays
        if (state.dndStamp === "" && stamp === "-") { state.dndStamp = stamp; return }
        const to = Share.targets("do-not-disturb");
        if (!to.length) return;
        const want = dndAutomation ? dndAutomation.automation.dnd === true : false;
        for (const t of to) Share.send({ type: "do-not-disturb", data: want ? "on" : "off", label: Language.t("bar.do_not_disturb"), from: "automations" }, t.id);
        console.log(`automations: do not disturb ${want ? "on" : "off"}`);
        state.dndStamp = stamp;
    }

    // ── "set": { "brightness": 40, "map-scheme": "dark" }: each sent through Share to whoever takes that
    // type (Share.settable) when the automation's time starts, and withdrawn when it ends: the receiver puts
    // back what was there before. The automations never name a pill; nobody takes it: nothing happens (until
    // one comes). A change by hand holds until the next start or end, as for the theme. The parcel's id
    // is made from the type and the stamp, so it's withdrawn after a restart too. ──
    property var setAutomations: ({})         // type → the automation whose time it is ({ index, automation, start, end }) and a pill takes it, or null
    property var setWanted: ({})        // (the same, taken or not)
    readonly property var setTypes: {
        const out = [];
        for (const r of automations)
            if (r.set && typeof r.set === "object" && !Array.isArray(r.set))
                for (const k of Object.keys(r.set)) if (!out.includes(k)) out.push(k);
        return out;
    }
    function setKey(type, stamp) { return type + "|" + stamp }
    // what an automation set is taken back from whoever takes the type (by its id: the type and stamp)
    function takeBack(type, was) {
        for (const t of Share.targets(type)) Share.withdraw({ to: t.id, id: Share.idOf("automations", setKey(type, was)) }, "automations");
    }
    function setStamp(type, stamp) { const o = Object.assign({}, state.setStamps); o[type] = stamp; state.setStamps = o }
    function checkSet(now) {
        const out = {};
        // (and the ones set last time: an automation taken out of config.json while it held is taken back)
        const types = setTypes.concat(Object.keys(state.setStamps ?? {}).filter(t => !setTypes.includes(t)));
        for (const type of types) {
            if (!Share.settable.includes(type)) { warnOnce(`"set": "${type}" can't be set by an automation: ${Share.settable.join(", ")}`); continue }
            const c = find(now, r => r.set?.[type] !== undefined && r.set?.[type] !== null);
            out[type] = c;
            const stamp = stampOf(c), was = state.setStamps?.[type] ?? "";
            if (!stateRead || stamp === was) continue;
            // the first time, outside every automation's time: nothing to take back, what was set by hand stays
            if (was === "" && stamp === "-") { setStamp(type, stamp); continue }
            const to = Share.targets(type);
            if (!to.length) continue;                   // (nobody takes it yet: again when one comes)
            if (was && was !== "-") takeBack(type, was);
            if (c)
                for (const t of to) Share.send({ type: type, data: String(c.automation.set[type]), label: Language.t("bar.automations"),
                                                 from: "automations", key: setKey(type, stamp) }, t.id);
            setStamp(type, stamp);
            console.log(`automations: ${type} ${c ? c.automation.set[type] : "back"}`);
        }
        setWanted = out;
        // (said in the status only while a pill takes it: nobody there, nothing set, nothing said)
        const shown = {};
        for (const t of Object.keys(out)) shown[t] = out[t] && Share.targets(t).length ? out[t] : null;
        setAutomations = shown;
    }
    // the automations turned off: what they set is taken back
    function setBack() {
        for (const type of Object.keys(state.setStamps ?? {})) {
            const was = state.setStamps[type];
            if (!was || was === "-") continue;
            takeBack(type, was);
            setStamp(type, "-");
        }
        setAutomations = ({}); setWanted = ({});
    }

    // ── the night light: hyprsunset (started by hyprland.lua), set through hyprctl ──
    property string nightStamp: ""      // in memory: at every start of the bar it's set again
    function checkNight(now) {
        if (!automations.some(r => r.nightLight !== undefined)) { nightAutomation = null; nightBack(); return }
        nightAutomation = find(now, r => r.nightLight !== undefined);
        const k = nightAutomation ? kelvin(nightAutomation.automation.nightLight) : 0;
        if (k > 0 && !scanned) { scan.restart(); return }    // the windows first: no warm flash before a pause
        const paused = k > 0 && nightPause !== "";
        const stamp = stampOf(nightAutomation) + (paused ? "+paused" : "");
        if (stamp === nightStamp || night.running) return;
        if (paused !== nightStamp.endsWith("+paused") && nightStamp !== "")
            console.log(paused ? `automations: night light paused (${nightPause})` : "automations: night light back");
        setNight(paused ? 0 : k, stamp);
    }

    // ── when the night light pauses: colours that must be right ──
    // config.json's "nightLightExceptions": { "apps": [...], "fullscreen": true }. "apps": window classes
    // (`hyprctl clients`), as case-insensitive patterns (regular expressions); without "apps" the list
    // below. "fullscreen": any fullscreen window (a film in the browser, a game); false: only the apps.
    // A window counts while it's on screen: on a monitor's workspace or its open special workspace.
    // Watched only while a night-light automation warms the screen (Hyprland's window events, then one
    // `hyprctl -j clients` / `monitors`).
    readonly property var defaultExceptionApps: [
        "krita", "^gimp", "inkscape", "darktable", "rawtherapee", "digikam", "blender",
        "kdenlive", "shotcut", "openshot", "resolve", "^obs$", "com.obsproject.studio",
        "^mpv$", "^vlc$", "celluloid", "totem", "steam_app_", "gamescope"
    ]
    readonly property var exceptionApps: {
        const list = Array.isArray(Config.nightLightExceptions.apps) ? Config.nightLightExceptions.apps : defaultExceptionApps;
        const out = [];
        for (const a of list) {
            try { out.push(new RegExp(String(a), "i")) }
            catch (e) { warnOnce(`nightLightExceptions: "${a}" isn't a pattern`) }
        }
        return out;
    }
    readonly property bool exceptFullscreen: Config.nightLightExceptions.fullscreen !== false
    property string nightPause: ""          // why it's paused now: a window's class, "fullscreen: <class>", "by hand"
    property string windowPause: ""         // what the windows say
    property string handPause: ""           // `ipc call automations pause`: the night automation's stamp it was paused in
    readonly property bool watching: on && nightAutomation !== null && kelvin(nightAutomation.automation.nightLight) > 0
    property bool scanned: false            // the windows read since watching started
    onExceptionAppsChanged: if (watching) scan.restart()       // config.json edited: look again
    onExceptFullscreenChanged: if (watching) scan.restart()
    onWatchingChanged: { scanned = false; if (watching) scan.restart(); else windowPause = "" }
    function updatePause() {
        const hand = handPause !== "" && handPause === stampOf(nightAutomation);
        if (!hand) handPause = "";
        const why = hand ? "by hand" : windowPause;
        if (why === nightPause) return;
        nightPause = why;
        checkNight(Date.now());
    }
    onWindowPauseChanged: updatePause()
    onHandPauseChanged: updatePause()
    onNightAutomationChanged: updatePause()

    readonly property var windowEvents: ["openwindow", "closewindow", "movewindowv2", "workspacev2", "focusedmonv2",
        "fullscreen", "activespecialv2", "moveworkspacev2", "monitoraddedv2", "monitorremovedv2", "changefloatingmode"]
    Connections {
        target: Hyprland
        enabled: root.watching
        function onRawEvent(event) { if (root.windowEvents.includes(event.name)) scan.restart() }
    }
    Timer { id: scan; interval: 250; onTriggered: { if (windows.running) restart(); else windows.running = true } }
    Process {
        id: windows
        command: ["sh", "-c", "hyprctl -j clients; printf '\\n\\036\\n'; hyprctl -j monitors"]
        stdout: StdioCollector {
            onStreamFinished: {
                if (!root.watching) return;
                try {
                    const [clients, monitors] = text.split("\x1e").map(t => JSON.parse(t));
                    const shown = new Set();
                    for (const m of monitors) {
                        if (m.activeWorkspace) shown.add(m.activeWorkspace.id);
                        if (m.specialWorkspace && m.specialWorkspace.id) shown.add(m.specialWorkspace.id);
                    }
                    let why = "";
                    for (const c of clients) {
                        if (!c.mapped || c.hidden || !shown.has(c.workspace?.id)) continue;
                        const cls = c.class || c.initialClass || "";
                        if (root.exceptionApps.some(re => re.test(cls))) { why = cls; break }
                        if (root.exceptFullscreen && (c.fullscreen & 2) && !why) why = `fullscreen: ${cls}`;
                    }
                    root.windowPause = why;
                    if (!root.scanned) { root.scanned = true; later.restart() }
                } catch (e) { console.warn("automations: reading the windows:", e) }
            }
        }
    }
    // the automations let go of the night light (switched off, its automations gone): normal again if they'd warmed it
    function nightBack() { if (nightStamp !== "" && nightStamp !== "-" && !night.running) setNight(0, "") }
    function setNight(k, stamp) {
        night.stamp = stamp;
        night.command = k > 0 ? ["hyprctl", "hyprsunset", "temperature", String(k)] : ["hyprctl", "hyprsunset", "identity"];
        night.running = true;
    }
    Process {
        id: night
        property string stamp: ""
        stdout: StdioCollector {
            onStreamFinished: {
                // ok: done, and look again (the windows may have changed meanwhile)
                if (text.trim() === "ok") { root.nightStamp = night.stamp; console.log(`automations: night light ${night.command.slice(2).join(" ")}`); later.restart() }
                else root.warnOnce(`the night light needs hyprsunset running (hyprctl said: ${text.trim()}); trying again`);
            }
        }
    }

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    StateFile {         // what the automations last applied (the theme's is in Theme.qml's state)
        id: stateFile
        name: "automations.json"
        onLoaded: { root.stateRead = true; later.restart() }
        onLoadFailed: { root.stateRead = true; later.restart() }
        JsonAdapter {
            id: state
            property string dndStamp: ""
            property var setStamps: ({})        // "set": type → the stamp last applied
            property var launches: ({})         // "launch": automation index → { stamp, unit, close } last started
            property var appsSince: ({})        // "app": appKey → since when its windows are open (ms)
        }
    }
    property bool stateRead: false

    // `ipc call automations now`: what the automations say now ("dark until 15:02 (automation 2) · …") or
    // "no automation now", then the weather they see ("(snow, -2 °C)"), if any; "off"
    // ("automationsOn": false) or "no automations".
    IpcHandler {
        target: "automations"
        function now(): string {
            root.check();
            if (!root.available) return "no automations";
            if (!root.on) return "off";
            const say = (c, what) => c ? `${what(c.automation)} until ${DateTime.time(c.end)} (automation ${c.index + 1})` : "";
            const parts = [say(root.current, r => r.variant ?? r.theme),
                           say(root.dndAutomation, r => `dnd ${r.dnd === true ? "on" : "off"}`),
                           say(root.nightAutomation, r => `night light ${root.kelvin(r.nightLight) || "off"}` + (root.nightPause ? ` paused (${root.nightPause})` : "")),
                           ...Object.keys(root.setAutomations).map(t => say(root.setAutomations[t], r => `${t} ${r.set[t]}`)),
                           say(root.wallAutomation, r => `wallpaper ${r.wallpaper}`),
                           say(root.modeAutomation, r => `mode ${r.mode}`),
                           ...root.automations.map((r, i) => typeof r.launch === "string" ? say(root.holding(i, Date.now()), r => `launched ${r.launch}`) : "")].filter(s => s);
            const context = [root.weatherNow, isFinite(root.tempNow) ? root.tempNow + " °C" : ""].filter(s => s).join(", ");
            return `${parts.length ? parts.join(" · ") : "no automation now"}${context ? ` (${context})` : ""}`;
        }
        // the night light to normal colours until it's called again or its automation's time ends
        // (a keybind for colour work the window list doesn't know); "paused" / "back" / "no night light now"
        function pause(): string { return setPause(!root.handPause) }
        // as `notifs dnd`: set whatever it was, or read
        function setPause(on: bool): string {
            if (!root.watching) return "no night light now";
            if (on !== !!root.handPause) root.handPause = on ? root.stampOf(root.nightAutomation) : "";
            return root.handPause ? "paused" : "back";
        }
        function pauseState(): string { return !root.watching ? "no night light now" : root.handPause ? "paused" : "back" }
    }
    property var warned: ({})
    function warnOnce(text) { if (!warned[text]) { warned[text] = true; console.warn(`config.json automations: ${text}`) } }

    // every half minute while on (a wake from suspend shows up at the next one); and when the automations,
    // the place or the switch change
    Timer { interval: 30000; running: root.on; repeat: true; triggeredOnStart: true; onTriggered: root.check() }
    Timer { id: later; interval: 300; onTriggered: root.check() }
    onAutomationsChanged: later.restart()
    onOnChanged: later.restart()
    onLatChanged: later.restart()
    // an answer came, or who takes what changed (the weather changed; a do-not-disturb taker came): check again
    Connections {
        target: Share
        function onChangesChanged() {
            const w = root.weatherNow + JSON.stringify(root.weatherHours), ev = JSON.stringify(root.eventsToday);
            root.weatherHeard();
            root.eventsHeard();
            if (root.weatherNow + JSON.stringify(root.weatherHours) !== w || JSON.stringify(root.eventsToday) !== ev || root.on && (state.dndStamp !== root.stampOf(root.dndAutomation)
                    || root.setTypes.some(t => (state.setStamps?.[t] ?? "") !== root.stampOf(root.setWanted[t] ?? null)))) later.restart();
        }
    }
}
