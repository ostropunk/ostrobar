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
}
