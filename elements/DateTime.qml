pragma Singleton
import QtQuick
import Quickshell

// How times and dates read, for every pill: config.json's "dateTime" (a 12- or 24-hour clock, the
// date format, the first day of the week, week numbers), each "" following the language's locale.
// A pill can have its own: { "<pill>": { "dateTime": { "clock": "12h" } } } (ButtonPill / CardPill
// `dateTime`), passed as the last argument here: what it leaves out comes from config.json. Like a
// pill's own look over the theme.
//
//   DateTime.time(ms, root.dateTime)        "14:05" or "2:05 PM"
//   DateTime.date(d, root.dateTime)         "2026-11-25", "25/11/2026" …
//   DateTime.weekStartOf(d, o), weekNumber(d, o), weekNumbers(o), weekStart(o)
//
// Only for what people read: a time handed to another program (khal's event times) stays Language.hhmm.
Singleton {
    id: root
    readonly property var cfg: Config.data.dateTime && typeof Config.data.dateTime === "object" ? Config.data.dateTime : ({})
    // a pill's own setting first, then config.json's; "" or missing: not set
    function opt(o, k) {
        if (o && o[k] !== undefined && o[k] !== "" && o[k] !== null) return o[k];
        const v = cfg[k];
        return v === "" || v === null ? undefined : v;
    }

    // ── the clock ──
    function twelveHour(o) {
        const c = opt(o, "clock");
        if (c === "12h") return true;
        if (c === "24h") return false;
        return /a/i.test(Language.locale.timeFormat(Locale.ShortFormat));     // the language's own
    }
    function timeFormat(o, seconds) {
        return (twelveHour(o) ? "h:mm" : "HH:mm") + (seconds ? ":ss" : "") + (twelveHour(o) ? " AP" : "");
    }
    function time(ms, o, seconds) { return Language.locale.toString(new Date(ms), timeFormat(o, seconds)) }

    // ── dates ──
    readonly property var presets: ({
        "iso": "yyyy-MM-dd",        // 2026-11-25
        "dmy": "dd/MM/yyyy",        // 25/11/2026
        "mdy": "MM/dd/yyyy",        // 11/25/2026
        "dots": "dd.MM.yyyy",       // 25.11.2026
        "long": "d MMM yyyy"        // 25 Nov 2026
    })
    // a preset's name, "language" (the locale's short date), or a pattern of your own ("ddd d MMM");
    // not set: ISO
    function dateFormat(o) {
        const d = opt(o, "date");
        if (!d) return presets.iso;
        if (d === "language") return Language.locale.dateFormat(Locale.ShortFormat);
        return presets[d] ?? d;
    }
    // the same without the year (a narrow bar's short form)
    function shortDateFormat(o) {
        return dateFormat(o).replace(/^y+[^dMy]*/, "").replace(/[^dMy]*y+$/, "").replace(/y+/, "");
    }
    function date(d, o, short) { return Language.locale.toString(d, short ? shortDateFormat(o) : dateFormat(o)) }

    // ── weeks ──
    // the first day: 0 Sunday … 6 Saturday (as Date.getDay())
    readonly property var dayNames: ({ "sunday": 0, "monday": 1, "saturday": 6 })
    function weekStart(o) {
        const w = opt(o, "weekStart");
        if (w !== undefined && w in dayNames) return dayNames[w];
        return Language.locale.firstDayOfWeek % 7;          // Qt: Sunday 0 or 7, Monday 1 …
    }
    function weekNumbers(o) { const w = opt(o, "weekNumbers"); return w === undefined ? true : w === true }
    function addDays(d, n) { return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n) }
    function weekStartOf(d, o) { return addDays(d, -((d.getDay() - weekStart(o) + 7) % 7)) }
    // a week starting on Monday: ISO 8601 (week 1 holds the first Thursday); on another day: week 1
    // holds 1 January (the US way)
    function weekNumber(d, o) {
        const first = weekStartOf(d, o);
        if (weekStart(o) === 1) {
            const t = new Date(Date.UTC(first.getFullYear(), first.getMonth(), first.getDate() + 3));
            const y0 = new Date(Date.UTC(t.getUTCFullYear(), 0, 1));
            return Math.floor((t - y0) / 86400000 / 7) + 1;
        }
        const last = addDays(first, 6);
        const start1 = weekStartOf(new Date(last.getFullYear(), 0, 1), o);
        return Math.round((first - start1) / 86400000 / 7) + 1;
    }
}
