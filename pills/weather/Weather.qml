pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// The weather for the bar's place (elements/Location.qml) from a forecast service that needs no key
// (scripts/weather.py: SMHI, Open-Meteo, MET Norway, DWD via Bright Sky, FMI; the pill's "provider").
Singleton {
    id: root

    // where: the bar's place (elements/Location.qml), which the theme rules use too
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
    onProviderChanged: refreshLater.restart()
    onModelChanged: refreshLater.restart()
    Timer { id: refreshLater; interval: 300; onTriggered: root.refresh() }

    function refresh() {
        if (proc.running) return;
        proc.command = ["python3", "-I", Quickshell.shellPath("pills/weather/scripts/weather.py"), "--lat", String(Location.lat), "--lon", String(Location.lon),
                        "--provider", provider || "smhi", "--model", model, "--contact", contact];
        proc.running = true;
    }
    Process {
        id: proc
        stdout: StdioCollector {
            id: out
            onStreamFinished: {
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
    onSeenChanged: if (seen && Date.now() - fetched > maxAge) refreshLater.restart()
    Component.onCompleted: {
        if (seen) refreshLater.restart();
        // ── what it gives the bar and other pills (Share: the rules by the weather) ──
        Share.accept("weather.now", { types: [], label: () => L.t("Weather"), icon: "weatherPartlyCloudy",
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
        Quickshell.execDetached(["sh", "-c", 'rm -f "$1"/weather-*.json "$1"/smhi-*.json', "forget", (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar"]);
        refreshLater.restart();
    }

    // the weather now as one word: clear, partly, cloudy, fog, rain, sleet, snow, thunder ("" unknown)
    // (the "weather" question's condition: the rules' words)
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
    // the location finished loading from the saved settings → fetch for it
    // wait until both lat and lon have changed (they're set one after the other)
    Timer { id: relocate; interval: 300; onTriggered: root.refresh() }
    // another place: the old place's forecast goes at once (it would show under the new name)
    function moved() { now = null; hours = []; days = []; sun = { rise: 0, set: 0 }; error = ""; outside = false; relocate.restart() }
    Connections { target: Location; function onLatChanged() { root.moved() } function onLonChanged() { root.moved() } }

    // qs -p ~/.config/quickshell/ostrobar ipc call weather setLocation Berlin 52.5244 13.4105
    IpcHandler {
        target: "weather"
        function setLocation(name: string, lat: real, lon: real): void { Location.set(name, lat, lon) }
        function refresh(): void { root.refresh() }
    }

    // ───────── SMHI's 27 weather symbols (Wsymb2) ─────────
    readonly property var descriptions: ["", "Clear sky", "Nearly clear sky", "Variable cloudiness", "Halfclear sky",
        "Cloudy sky", "Overcast", "Fog", "Light rain showers", "Moderate rain showers", "Heavy rain showers",
        "Thunderstorm", "Light sleet showers", "Moderate sleet showers", "Heavy sleet showers", "Light snow showers",
        "Moderate snow showers", "Heavy snow showers", "Light rain", "Moderate rain", "Heavy rain", "Thunder",
        "Light sleet", "Moderate sleet", "Heavy sleet", "Light snowfall", "Moderate snowfall", "Heavy snowfall"]
    function describe(sym) { return L.t(descriptions[sym] ?? "") }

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
        const pts = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
        return L.t(pts[Math.round(((deg % 360) + 360) % 360 / 45) % 8]);
    }
    // … in words, for screen readers ("from the north")
    function compassSpoken(deg) {
        const pts = ["from the north", "from the northeast", "from the east", "from the southeast", "from the south",
                     "from the southwest", "from the west", "from the northwest"];
        return L.t(pts[Math.round(((deg % 360) + 360) % 360 / 45) % 8]);
    }
    // what it keeps about you, forgotten with ⚙ → Privacy → Forget everything (elements/Privacy.qml)
    QtObject { Component.onCompleted: Privacy.keeps("weather", () => L.t("the forecasts kept for a while (with the place they are for)"), () => { root.forget() }) }

}
