pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// The weather for the bar's place (elements/Location.qml) from a forecast service that needs no key
// (scripts/weather.py: SMHI, Open-Meteo, MET Norway, DWD via Bright Sky, FMI; the pill's "provider").
Singleton {
    id: root

    // where: the bar's place (elements/Location.qml), which the automations use too
    readonly property string place: Location.name

    property var now: null
    property var hours: []
    property var days: []
    property var sun: ({ rise: 0, set: 0 })
    property bool stale: false
    property string error: ""
    property bool outside: false          // the place is outside the provider's area
    property real fetched: 0
    property string providerName: ""      // as the script names it ("SMHI", "Open-Meteo · icon_seamless")

    // its settings (WeatherConfig.json, yours over them), read here: the same with or without the pill on
    // the bar (config.json "services"); a change fetches again
    readonly property var settings: Config.settingsOf("weather")
    readonly property string provider: settings.provider || "smhi"
    readonly property string model: settings.model ?? ""
    readonly property string contact: settings.contact ?? ""
    onProviderChanged: Qt.callLater(refresh)        // (callLater: several changes at once, one fetch)
    onModelChanged: Qt.callLater(refresh)

    // what a fetch is for: the place and the provider's settings. One asked for while another runs
    // isn't started then: when the running one ends for something else (moved meanwhile, another
    // provider), its forecast is dropped and the fetch made again for what's wanted now
    function wanted() { return [Location.lat, Location.lon, provider, model, contact].join(" ") }
    property string fetching: ""
    property bool again: false            // … once the running one has ended
    function refresh() {
        if (!Location.ready) return;        // (your place still comes from the keyring: not Stockholm's first)
        if (proc.running) { if (fetching !== wanted()) again = true; return }
        fetching = wanted();
        const at = Location.outward(Location.lat, Location.lon);       // (your home only to ~200 m with "roundHome")
        proc.command = ["python3", "-I", Quickshell.shellPath("pills/weather/scripts/weather.py"), "--lat", String(at.lat), "--lon", String(at.lon),
                        "--provider", provider || "smhi", "--model", model, "--contact", contact];
        proc.running = true;
    }
    Process {
        id: proc
        onRunningChanged: if (!running && root.again) { root.again = false; Qt.callLater(root.refresh) }
        stdout: StdioCollector {
            id: out
            onStreamFinished: {
                if (root.fetching !== root.wanted()) { Qt.callLater(root.refresh); return }   // (pending answers wait for that one)
                let j;
                try { j = JSON.parse(out.text) } catch (e) { root.error = "bad data"; root.fetchedNow(); return }
                root.providerName = j.provider ?? "";
                root.outside = j.outside === true;
                if (!j.ok) { root.error = j.error || "error"; console.warn("weather:", root.error); root.fetchedNow(); return }
                root.error = "";
                root.now = j.now; root.hours = j.hours; root.days = j.days; root.sun = j.sun;
                root.stale = j.stale;
                root.fetched = Date.now();
                root.fetchedNow();
            }
        }
    }
    // every half hour while a weather pill is seen (elements/Seen.qml); without one (its services only:
    // config.json "services"), only when asked (the "weather" question, below)
    readonly property bool seen: Seen.any("weather")
    readonly property int maxAge: 30 * 60000
    Timer { interval: root.maxAge; running: root.seen; repeat: true; onTriggered: root.refresh() }
    onSeenChanged: if (seen && Date.now() - fetched > maxAge) Qt.callLater(refresh)
    Component.onCompleted: {
        if (seen) Qt.callLater(refresh);
        // ── what it gives the bar and other pills (Share: the automations by the weather) ──
        Share.accept("weather.now", { types: [], label: () => Language.t("weather.weather"), icon: "weatherPartlyCloudy",
            answers: { "weather": (q, reply) => root.whenFresh(() => reply(root.now ? { condition: root.condition(root.now.symbol), temp: root.now.temp ?? null,
                                                                                       place: root.place,
                                                                                       hours: root.hours.map(h => ({ at: h.t, condition: root.condition(h.symbol) })),
                                                                                       days: root.days.map(x => ({ date: x.date, condition: root.condition(x.symbol), min: x.min, max: x.max })) } : null)) } });
    }
    // the forecast as it is, or once a fetch has made it fresh (no older than maxAge)
    property var pending: []        // waiting for the fetch that's running
    function whenFresh(fn) {
        if (now && Date.now() - fetched < maxAge) { fn(); return }
        pending.push(fn);
        refresh();
    }
    function fetchedNow() {
        const l = pending;
        pending = [];
        for (const fn of l) fn();
        Share.changed();
    }

    // forget (⚙ → Privacy): the forecasts kept in the cache, named by their place; fetched again
    function forget() {
        forgetting.running = true;
    }
    Process {
        id: forgetting
        command: ["sh", "-c", 'rm -f "$1"/weather-*.json "$1"/smhi-*.json', "forget", Paths.cache]
        onExited: root.refresh()
    }

    // the weather now as one word: clear, partly, cloudy, fog, rain, sleet, snow, thunder ("" unknown)
    // (the "weather" question's condition: the automations' words)
    function condition(sym) {
        if (sym === 1 || sym === 2) return "clear";
        if (sym === 3 || sym === 4) return "partly";
        if (sym === 5 || sym === 6) return "cloudy";
        if (sym === 7) return "fog";
        if (sym === 11 || sym === 21) return "thunder";
        if ((sym >= 8 && sym <= 10) || (sym >= 18 && sym <= 20)) return "rain";
        if ((sym >= 12 && sym <= 14) || (sym >= 22 && sym <= 24)) return "sleet";
        if ((sym >= 15 && sym <= 17) || (sym >= 25 && sym <= 27)) return "snow";
        return "";
    }
    // another place: the old place's forecast goes at once (it would show under the new name)
    function moved() { now = null; hours = []; days = []; sun = { rise: 0, set: 0 }; error = ""; outside = false; Qt.callLater(refresh) }
    Connections { target: Location; function onLatChanged() { root.moved() } function onLonChanged() { root.moved() }
        function onReadyChanged() { if (Location.ready && (root.seen || root.pending.length)) Qt.callLater(root.refresh) } }

    // qs -p ~/.config/quickshell/ostrobar ipc call weather setLocation Berlin 52.5244 13.4105
    IpcHandler {
        target: "weather"
        function setLocation(name: string, lat: real, lon: real): void { Location.set(name, lat, lon) }
        function refresh(): void { root.refresh() }
    }

    // ───────── SMHI's 27 weather symbols (Wsymb2) ─────────
    function describe(sym) { return sym >= 1 && sym <= 27 ? Language.t("weather.symbol." + sym) : "" }     // weather.symbol.1 … 27

    function icon(sym, night) {
        const i = n => Theme.icon("weather" + n);
        if (sym === 1) return night ? i("ClearNight") : i("Clear");
        if (sym >= 2 && sym <= 4) return night ? i("PartlyCloudyNight") : i("PartlyCloudy");
        if (sym === 5 || sym === 6) return i("Cloudy");                                    // cloudy / overcast
        if (sym === 7) return i("Fog");
        if (sym === 8 || sym === 18) return night ? i("ShowersNight") : i("Showers");       // light rain (showers)
        if (sym === 9 || sym === 19) return i("Rain");
        if (sym === 10 || sym === 20) return i("HeavyRain");
        if (sym === 11 || sym === 21) return i("Thunder");
        if ((sym >= 12 && sym <= 14) || (sym >= 22 && sym <= 24)) return i("Sleet");
        if (sym >= 15 && sym <= 17) return night ? i("SnowShowersNight") : i("SnowShowers");
        if (sym >= 25 && sym <= 27) return i("Snow");                                       // snowfall
        return i("Cloudy");
    }
    function tint(sym, night) {
        if (sym === 1 || (sym >= 2 && sym <= 4)) return night ? Theme.blue : Theme.yellow;
        if (sym === 11 || sym === 21) return Theme.purple;
        if ((sym >= 15 && sym <= 17) || sym >= 25) return Theme.text;
        if ((sym >= 8 && sym <= 10) || (sym >= 18 && sym <= 20)) return Theme.blue;
        if ((sym >= 12 && sym <= 14) || (sym >= 22 && sym <= 24)) return Theme.aqua;
        return Theme.textSoft;
    }

    // wind direction (where it blows from) as a compass point
    function compass(deg) {
        const pts = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
        return Language.t("weather.compass." + pts[Math.round(((deg % 360) + 360) % 360 / 45) % 8]);
    }
    // … in words, for screen readers ("from the north")
    function compassSpoken(deg) {
        const pts = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
        return Language.t("weather.compass_spoken." + pts[Math.round(((deg % 360) + 360) % 360 / 45) % 8]);
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("weather", () => Language.t("weather.the_forecasts_kept_for_a_while"), () => { root.forget() }) }

}
