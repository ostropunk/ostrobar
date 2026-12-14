pragma Singleton
import QtQuick
import Quickshell

// Units for what people read, for every pill: config.json's "units" ("temperature": "celsius" or
// "fahrenheit"), "" following the language's region (US English: Fahrenheit). A pill can have its
// own: { "<pill>": { "units": { "temperature": "fahrenheit" } } } (ButtonPill / CardPill `units`),
// passed as the last argument here; what it leaves out comes from config.json. Like DateTime.
// Values stay metric inside (the weather services, the sensors, thresholds like "hot at 75 °C");
// only what's shown is converted.
//
//   Units.temp(12, root.units)          "12°" or "54°"
//   Units.temp(54, root.units, true)    "54°C" or "129°F"
//   Units.number(2.4, 1)                "2.4" or "2,4" (the language's decimal mark)
//   Units.percent(50)                   "50%" or "50 %"
//   Units.size(bytes), Units.mib(m)     "2.4 MB", "15.6 GiB" (French: Mo, Gio)
Singleton {
    id: root
    readonly property var cfg: Config.data.units && typeof Config.data.units === "object" ? Config.data.units : ({})
    function opt(o, k) {
        if (o && o[k] !== undefined && o[k] !== "" && o[k] !== null) return o[k];
        const v = cfg[k];
        return v === "" || v === null ? undefined : v;
    }
    function fahrenheit(o) {
        const t = opt(o, "temperature");
        if (t === "fahrenheit") return true;
        if (t === "celsius") return false;
        return Language.locale.measurementSystem === Locale.ImperialUSSystem;
    }
    // a temperature in °C as shown: rounded, "°", and with `unit` its letter
    function temp(c, o, unit) {
        if (c === undefined || c === null || isNaN(c)) return "–";
        const f = fahrenheit(o);
        return Math.round(f ? c * 9 / 5 + 32 : c) + "°" + (unit ? (f ? "F" : "C") : "");
    }

    // ── numbers as the bar's language writes them, for what people read (what a program reads stays as it is) ──
    // its decimal mark: 2.4 or 2,4 (`digits` after it, 0 by default)
    function number(x, digits) { return Language.locale.toString(Number(x), "f", digits ?? 0) }
    // "50%" or "50 %"
    function percent(x, digits) { return Language.t("bar.percent", { n: number(x, digits) }) }
    // a file's size: "820 B", "14 kB", "2.4 MB" (or "Mo"…: the language's units)
    function size(b) {
        return b < 1024 ? Language.t("bar.size_b", { n: b }) : b < 1048576 ? Language.t("bar.size_kb", { n: Math.round(b / 1024) })
            : Language.t("bar.size_mb", { n: number(b / 1048576, 1) });
    }
    // memory: "512 MiB", "15.6 GiB" (from MiB)
    function mib(m) { return m >= 1024 ? Language.t("bar.size_gib", { n: number(m / 1024, 1) }) : Language.t("bar.size_mib", { n: Math.round(m) }) }
}
