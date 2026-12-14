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
//   DateTime.when(ms, root.dateTime)        "14:05", "Tue 14:05", "3 Nov" (when a mail or message came)
//   DateTime.clock(s), DateTime.duration(s) "3:05" (a player, a timer), "1 h 5 min"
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
    // the hour alone, for a row of hours: "18"; on a 12-hour clock "6PM" with `ap`, else "6" (a row says
    // AM/PM on its first hour and where it turns, 12)
    // (Qt's "h" without "AP" in the same pattern counts 0–23: the 12-hour number is worked out here)
    function hour(ms, o, ap) {
        const h = new Date(ms).getHours();
        return hourOnFace(h, o) + (ap ? amPm(h, o) : "");
    }
    // the hour as a clock face shows it (0–23 → "18", or "6" on a 12-hour clock) and its AM/PM text ("" on 24 h)
    function hourOnFace(h, o) { return twelveHour(o) ? String(h % 12 || 12) : String(h).padStart(2, "0") }
    function amPm(h, o) { return twelveHour(o) ? Language.locale.toString(new Date(2000, 0, 1, h), "AP") : "" }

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

    // ── when something came, for a list (mail, messages, notifications): today its time; this past
    // week the day and time ("Tue 14:05"); this year "3 Nov"; before that the date. `long` (one
    // message open): the time always, "3 Nov 14:05", "3 Nov 2025 14:05" ──
    function when(ms, o, long) {
        if (!ms) return "";
        const d = new Date(ms), now = new Date();
        if (d.toDateString() === now.toDateString()) return time(ms, o);
        if (!long && now - d < 6 * 86400000) return Language.locale.toString(d, "ddd " + timeFormat(o));
        if (d.getFullYear() === now.getFullYear()) return Language.locale.toString(d, long ? "d MMM " + timeFormat(o) : "d MMM");
        return Language.locale.toString(d, long ? "d MMM yyyy " + timeFormat(o) : dateFormat(o));
    }

    // ── lengths of time ──
    // a running time, as a player or a timer shows it: "3:05", "1:02:05"; `pad`: "03:05"
    function clock(s, pad) {
        s = Math.max(0, Math.round(s));
        const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), ss = String(s % 60).padStart(2, "0");
        return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${pad ? String(m).padStart(2, "0") : m}:${ss}`;
    }
    // a length in words, to the minute: "25 min", "1 h 5 min"
    function duration(s) {
        const m = Math.round(s / 60);
        return m < 60 ? Language.t("bar.duration_min", { minutes: m }) : Language.t("bar.duration_h_min", { hours: Math.floor(m / 60), minutes: m % 60 });
    }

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
