pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Hyprland

// Things that happen by themselves, by the clock or the sun: config.json's "rules" (examples there,
// commented out; the older name "themeRules" is read too). A rule has a time and sets any of:
//   { "from": "sunset", "to": "sunrise", "variant": "dark" }      the current scheme's dark variant
//   { "from": "22:00", "to": "06:30", "theme": "nord/dark" }       a whole theme
//   { "from": "23:00", "to": "07:00", "dnd": true }                do not disturb (who takes "do-not-disturb": the notification pill)
//   { "from": "sunset", "to": "sunrise", "nightLight": 3500 }      a warmer screen, in kelvin (hyprsunset)
//   { "weather": "snow", "wallpaper": "~/Pictures/snow/" }            a wallpaper (a file, or a folder)
//   { "from": "22:00", "to": "07:00", "set": { "brightness": 30, "map-scheme": "dark" } }
//        sent through Share to whoever takes it (the brightness pill, the map; Share.settable lists
//        the types), taken back when its time ends
// Besides its time, a rule can ask for a "season" (spring, summer, autumn, winter: by the month at the
// bar's place, flipped south of the equator) and the "weather" (clear, partly, cloudy, fog, rain,
// sleet, snow, thunder: Share's "weather" question, which the weather pill answers, on the bar or kept
// for its services (config.json "services"); without it a weather rule never holds),
// each a word or a list, a "forecast" (the same words: now, or the forecast says it within the next
// "within" hours, 1–12, default 3: { "forecast": "rain", "within": 2 }), and an "event": true while an event is on in the calendar, or words found in the
// event's title or its calendar's name ("meeting", ["standup", "Work"]; Share's "events" question).
// A rule without "from" / "to" holds all day while its conditions do (with "event": while the event is on).
// "from" / "to": "HH:MM", "sunrise" or "sunset" (at the bar's place, Location.qml, worked out here, no
// network), with an offset if you like: "sunset-30m", "sunrise+1h". A rule whose "to" is before its
// "from" goes over midnight. Each setting takes the first rule that names it and whose time it is.
//
// The theme: a rule switches when its time starts (or the bar starts, or wakes from suspend, inside a
// rule's time it hasn't applied yet), like `ipc call theme set`; no rule's time → it stays. Do not
// disturb and the night light are also set back (off, normal) when the time ends. A change by hand
// (the ⚙ card, the bell, ipc, a keybind) holds until the next start or end: which rule was last
// applied is kept (Theme.ruleStamp, rules.json), across restarts too (a rule is known by its place
// in the list and when it started, so editing the rules applies the one whose time it is again).
// The night light has no switch by hand: it's set again at every start of the bar (hyprsunset
// forgets it when it restarts). It pauses (normal colours) while a window where colours matter is
// on screen: config.json's "nightLightExceptions" (below), or by hand: `ipc call rules pause`.
// config.json's "rulesAuto" ("themeAuto" before): false turns the rules
// off without deleting them; the ⚙ card shows that switch when there are rules.
Singleton {
    id: root

    readonly property var rules: (Config.rules ?? []).filter(r => r && typeof r === "object")
    readonly property bool available: rules.length > 0
    readonly property bool on: available && Config.rulesAuto
    // the rule whose time it is for each setting: { index, rule, start, end } (ms), or null
    property var current: null      // the theme
    property var dndRule: null
    property var nightRule: null
    // for the ⚙ card: what the rules say now ("dark until 07:12 · do not disturb until 07:00"), or ""
    readonly property string status: [
        current ? `${current.rule.variant ? L.t(current.rule.variant) : current.rule.theme} ${L.t("until %1", DateTime.time(current.end))}` : "",
        dndRule && dndRule.rule.dnd ? `${L.t("do not disturb")} ${L.t("until %1", DateTime.time(dndRule.end))}` : "",
        nightRule && kelvin(nightRule.rule.nightLight)
            ? `${L.t("night light")} ${nightPause ? L.t("paused: %1", nightPause === "by hand" ? L.t("by hand") : nightPause) : L.t("until %1", DateTime.time(nightRule.end))}` : ""
    ].concat(Object.keys(setRules).filter(t => setRules[t]).map(t =>      // "set": "brightness 40 % until 07:00"
        `${setWords(t, setRules[t].rule.set[t])} ${L.t("until %1", DateTime.time(setRules[t].end))}`))
     .filter(s => s !== "").join(" · ")
    function setWords(type, v) {
        if (type === "brightness") return L.t("brightness %1 %", v);
        if (type === "map-scheme") return L.t("the map %1", v === "auto" ? L.t("Auto") : L.t(String(v)));
        return `${type} ${v}`;
    }

    // turned on or off in the ⚙ card: on applies the rules whose time it is right away
    function setOn(value) {
        Config.setValue("rulesAuto", value);
        if (value) { Theme.ruleStamp = ""; state.dndStamp = ""; nightStamp = "" }
        later.restart()
    }

    // the bar's place (elements/Location.qml), for the sun
    readonly property real lat: Location.lat
    readonly property real lon: Location.lon

    // sunrise and sunset (ms) on the day of `day` (a Date): NOAA's simplified algorithm, ±1–2 min,
    // as in pills/weather/scripts/weather.py. Polar day or night → NaN.
    function sunTimes(day) {
        const utc = Date.UTC(day.getFullYear(), day.getMonth(), day.getDate());
        const n = Math.round((utc - Date.UTC(day.getFullYear(), 0, 1)) / 86400000) + 1;
        const g = 2 * Math.PI / 365 * (n - 1);
        const eqt = 229.18 * (0.000075 + 0.001868 * Math.cos(g) - 0.032077 * Math.sin(g)
                              - 0.014615 * Math.cos(2 * g) - 0.040849 * Math.sin(2 * g));
        const decl = 0.006918 - 0.399912 * Math.cos(g) + 0.070257 * Math.sin(g) - 0.006758 * Math.cos(2 * g)
                     + 0.000907 * Math.sin(2 * g) - 0.002697 * Math.cos(3 * g) + 0.00148 * Math.sin(3 * g);
        const la = lat * Math.PI / 180;
        const c = Math.cos(90.833 * Math.PI / 180) / (Math.cos(la) * Math.cos(decl)) - Math.tan(la) * Math.tan(decl);
        if (c > 1 || c < -1) return { rise: NaN, set: NaN };
        const ha = Math.acos(c) * 180 / Math.PI;
        return { rise: utc + (720 - 4 * (lon + ha) - eqt) * 60000, set: utc + (720 - 4 * (lon - ha) - eqt) * 60000 };
    }
    // a rule's "from" / "to" on the day of `day` → ms, or NaN (and logged once) if it can't be read
    function at(spec, day) {
        const m = /^\s*(?:(sunrise|sunset)|(\d{1,2}):(\d{2}))\s*(?:([+-])\s*(\d+)\s*([mh]?))?\s*$/.exec(String(spec));
        if (!m) { warnOnce(`"${spec}" isn't a time: "HH:MM", "sunrise" or "sunset", maybe with "+30m" / "-1h"`); return NaN }
        let t;
        if (m[1]) t = sunTimes(day)[m[1] === "sunrise" ? "rise" : "set"];
        else t = new Date(day.getFullYear(), day.getMonth(), day.getDate(), +m[2], +m[3]).getTime();
        if (m[4]) t += (m[4] === "-" ? -1 : 1) * +m[5] * (m[6] === "h" ? 3600000 : 60000);
        return t;
    }
    // the first rule that sets something `sets` says yes to and whose time it is at `now` (ms):
    // { index, rule, start, end }, or null
    function find(now, sets) {
        const today = new Date(now);
        const shift = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
        for (let i = 0; i < rules.length; i++) {
            const r = rules[i];
            if (!sets(r)) continue;
            const cond = conditions(r, today);
            if (cond === null) continue;
            if (r.from === undefined && r.to === undefined) {     // no time: all day, while the conditions hold
                const day = shift(today, 0), e = eventFor(r, now);
                return { index: i, rule: r, start: e ? e.start : day.getTime(), end: e ? e.end : shift(day, 1).getTime(), cond };
            }
            // today's time, and yesterday's when it runs over midnight
            for (const d of [0, -1]) {
                const day = shift(today, d);
                const start = at(r.from, day);
                let end = at(r.to, day);
                if (!isFinite(start) || !isFinite(end)) break;
                if (end <= start) end = at(r.to, shift(day, 1));
                if (now >= start && now < end) { const e = eventFor(r, now); return { index: i, rule: r, start, end: e ? Math.min(end, e.end) : end, cond } }
            }
        }
        return null;
    }
    // a rule's "nightLight" → kelvin, 0 = off (true = 4000 K; 1000–20000)
    function kelvin(v) {
        if (v === true) return 4000;
        if (typeof v !== "number" || v <= 0) return 0;
        return Math.max(1000, Math.min(20000, Math.round(v)));
    }
    // what a setting's rules say now → a stamp: the rule and when it started, or "-" (no rule's time)
    function stampOf(c) { return c ? `${c.index}@${Math.round(c.start / 60000)}${c.cond ? ":" + c.cond : ""}` : "-" }

    // ── conditions besides the time ──
    // meteorological seasons: spring March–May … winter December–February (south: the other way round)
    function season(day) {
        const names = ["winter", "spring", "summer", "autumn"];
        const s = Math.floor(((day.getMonth() + 1) % 12) / 3);
        return names[lat < 0 ? (s + 2) % 4 : s];
    }
    readonly property var seasons: ["spring", "summer", "autumn", "winter"]
    readonly property var weathers: ["clear", "partly", "cloudy", "fog", "rain", "sleet", "snow", "thunder"]
    // the weather now: Share's "weather" question (the weather pill answers it, on the bar or kept for its
    // services: config.json "services"), asked only while a rule asks for the weather; asked again once
    // Share's answer is 15 min old. What's known stays while a new answer is coming.
    property string weatherNow: ""
    property var weatherHours: []       // the forecast: [{ at: ms, condition }]
    property string weatherQ: ""
    function weatherRead() {
        if (!rules.some(r => r.weather !== undefined || r.forecast !== undefined)) { weatherQ = ""; weatherNow = ""; weatherHours = []; return }
        weatherQ = Share.ask("weather", {});
        weatherHeard();
    }
    function weatherHeard() {
        if (!weatherQ) return;
        const a = Share.answers(weatherQ).find(x => x.answer?.condition);
        if (a) { weatherNow = a.answer.condition; weatherHours = Array.isArray(a.answer.hours) ? a.answer.hours : [] }
        else if (!Share.waiting(weatherQ)) { weatherNow = ""; weatherHours = [] }     // nobody answers: no weather
    }
    // a rule's "forecast" (words, as "weather"): now or within its "within" hours (1–12, default 3): the
    // first of them the weather says in that time, or "" (none, or no forecast)
    function forecastFor(r, now, words) {
        if (words.includes(weatherNow)) return weatherNow;
        const within = Math.max(1, Math.min(12, Number(r.within ?? 3) || 3)) * 3600000;
        const h = weatherHours.find(x => x.at >= now - 3600000 && x.at <= now + within && words.includes(x.condition));
        return h ? h.condition : "";
    }
    // ── a rule's "event": true (any event with a time), or words ("meeting", ["standup", "Work"]) found in
    // an event's title or its calendar's name: the rule holds while such an event is on. Share's "events"
    // question for today (the calendar pill answers it, on the bar or as a background service; kept 15
    // min, so an event added holds within that), asked only while a rule asks for events. An all-day
    // event counts only when the rule names it ("event": words), never for true. ──
    property var eventsToday: []
    property string eventsQ: ""
    function eventsRead(now) {
        if (!rules.some(r => r.event !== undefined && r.event !== false)) { eventsQ = ""; eventsToday = []; return }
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
    // the event a rule's "event" holds for at `now` (ms), the one ending last; or null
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
    // a rule's "season" / "weather": "" when it asks for neither, what holds ("winter|snow") when they
    // hold, null when they don't
    function conditions(r, day) {
        const list = (v, known, what) => {
            const l = (Array.isArray(v) ? v : [v]).map(x => String(x).toLowerCase());
            for (const x of l) if (!known.includes(x)) warnOnce(`"${x}" isn't a ${what}: ${known.join(", ")}`);
            return l;
        };
        const parts = [];
        if (r.season !== undefined) {
            const s = season(day);
            if (!list(r.season, seasons, "season").includes(s)) return null;
            parts.push(s);
        }
        if (r.weather !== undefined) {
            if (!list(r.weather, weathers, "weather").includes(weatherNow)) return null;
            parts.push(weatherNow);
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
        if ((r.from === undefined) !== (r.to === undefined)) { warnOnce(`a rule has "${r.from === undefined ? "to" : "from"}" without "${r.from === undefined ? "from" : "to"}"`); return null }
        return parts.join("|");
    }

    function check() {
        if (!on) {
            current = null; dndRule = null; nightRule = null; wallRule = null; Theme.ruleWallpaper = "";
            nightBack();                // off: the screen back to normal
            if (stateRead) setBack();   // and what "set" set, taken back
            return;
        }
        weatherRead();
        const now = Date.now();
        eventsRead(now);
        rules.forEach((r, i) => {
            if (!r.variant && !r.theme && r.dnd === undefined && r.nightLight === undefined && r.wallpaper === undefined && !r.set)
                warnOnce(`rule ${i + 1} sets none of "variant", "theme", "dnd", "nightLight", "wallpaper", "set"`);
        });
        checkTheme(now);
        checkDnd(now);
        checkSet(now);
        checkNight(now);
        checkWallpaper(now);
    }

    // ── the wallpaper: the rule's picture while its time and conditions hold, else the theme's own
    // (theming/apply.py, config.json "wallpaper"). Theme.ruleWallpaper carries it to apply.py. ──
    property var wallRule: null
    function checkWallpaper(now) {
        if (!rules.some(r => r.wallpaper !== undefined)) { wallRule = null; Theme.ruleWallpaper = ""; return }
        wallRule = find(now, r => typeof r.wallpaper === "string" && r.wallpaper !== "");
        Theme.ruleWallpaper = wallRule ? wallRule.rule.wallpaper : "";
    }

    // ── the theme: a new rule applies once, then a switch by hand holds ──
    function checkTheme(now) {
        current = find(now, r => r.variant || r.theme);
        if (!current) return;
        const stamp = stampOf(current);
        if (stamp === Theme.ruleStamp) return;
        const r = current.rule;
        let did;
        if (r.theme) { Theme.setTheme(r.theme); did = r.theme }
        else did = Theme.toVariant(r.variant);
        if (did === "") return;         // the scheme's variants not read yet: next time
        if (!did.includes("/")) console.log(`rule ${current.index + 1}: ${did}`);
        Theme.ruleStamp = stamp;
    }

    // ── do not disturb: on when a rule's time starts, off when it ends (sent through Share as
    // "do-not-disturb" to whoever takes it: the notification pill, on the bar or kept for its services;
    // without one, nothing) ──
    function checkDnd(now) {
        if (!rules.some(r => r.dnd !== undefined)) { dndRule = null; return }
        dndRule = find(now, r => r.dnd !== undefined);
        const stamp = stampOf(dndRule);
        if (!stateRead || stamp === state.dndStamp) return;
        // the first time, outside every rule's time: nothing to undo, a DND set by hand stays
        if (state.dndStamp === "" && stamp === "-") { state.dndStamp = stamp; return }
        const to = Share.targets("do-not-disturb");
        if (!to.length) return;
        const want = dndRule ? dndRule.rule.dnd === true : false;
        for (const t of to) Share.send({ type: "do-not-disturb", data: want ? "on" : "off", label: L.t("do not disturb"), from: "rules" }, t.id);
        console.log(`rules: do not disturb ${want ? "on" : "off"}`);
        state.dndStamp = stamp;
    }

    // ── "set": { "brightness": 40, "map-scheme": "dark" }: each sent through Share to whoever takes that
    // type (Share.settable) when the rule's time starts, and withdrawn when it ends: the receiver puts
    // back what was there before. The rules never name a pill; nobody takes it: nothing happens (until
    // one comes). A change by hand holds until the next start or end, as for the theme. The parcel's id
    // is made from the type and the stamp, so it's withdrawn after a restart too. ──
    property var setRules: ({})         // type → the rule whose time it is ({ index, rule, start, end }), or null
    readonly property var setTypes: {
        const out = [];
        for (const r of rules)
            if (r.set && typeof r.set === "object" && !Array.isArray(r.set))
                for (const k of Object.keys(r.set)) if (!out.includes(k)) out.push(k);
        return out;
    }
    function setKey(type, stamp) { return type + "|" + stamp }
    function setStamp(type, stamp) { const o = Object.assign({}, state.setStamps); o[type] = stamp; state.setStamps = o }
    function checkSet(now) {
        const out = {};
        // (and the ones set last time: a rule taken out of config.json while it held is taken back)
        const types = setTypes.concat(Object.keys(state.setStamps ?? {}).filter(t => !setTypes.includes(t)));
        for (const type of types) {
            if (!Share.settable.includes(type)) { warnOnce(`"set": "${type}" can't be set by a rule: ${Share.settable.join(", ")}`); continue }
            const c = find(now, r => r.set?.[type] !== undefined && r.set?.[type] !== null);
            out[type] = c;
            const stamp = stampOf(c), was = state.setStamps?.[type] ?? "";
            if (!stateRead || stamp === was) continue;
            // the first time, outside every rule's time: nothing to take back, what was set by hand stays
            if (was === "" && stamp === "-") { setStamp(type, stamp); continue }
            const to = Share.targets(type);
            if (!to.length) continue;                   // (nobody takes it yet: again when one comes)
            if (was && was !== "-")
                for (const t of to) Share.withdraw({ to: t.id, id: Share.idOf("rules", setKey(type, was)) }, "rules");
            if (c)
                for (const t of to) Share.send({ type: type, data: String(c.rule.set[type]), label: L.t("Rules"),
                                                 from: "rules", key: setKey(type, stamp) }, t.id);
            setStamp(type, stamp);
            console.log(`rules: ${type} ${c ? c.rule.set[type] : "back"}`);
        }
        setRules = out;
    }
    // the rules turned off: what they set is taken back
    function setBack() {
        for (const type of Object.keys(state.setStamps ?? {})) {
            const was = state.setStamps[type];
            if (!was || was === "-") continue;
            for (const t of Share.targets(type)) Share.withdraw({ to: t.id, id: Share.idOf("rules", setKey(type, was)) }, "rules");
            setStamp(type, "-");
        }
        setRules = ({});
    }

    // ── the night light: hyprsunset (started by hyprland.lua), set through hyprctl ──
    property string nightStamp: ""      // in memory: at every start of the bar it's set again
    function checkNight(now) {
        if (!rules.some(r => r.nightLight !== undefined)) { nightRule = null; nightBack(); return }
        nightRule = find(now, r => r.nightLight !== undefined);
        const k = nightRule ? kelvin(nightRule.rule.nightLight) : 0;
        if (k > 0 && !scanned) { scan.restart(); return }    // the windows first: no warm flash before a pause
        const paused = k > 0 && nightPause !== "";
        const stamp = stampOf(nightRule) + (paused ? "+paused" : "");
        if (stamp === nightStamp || night.running) return;
        if (paused !== nightStamp.endsWith("+paused") && nightStamp !== "")
            console.log(paused ? `rules: night light paused (${nightPause})` : "rules: night light back");
        setNight(paused ? 0 : k, stamp);
    }

    // ── when the night light pauses: colours that must be right ──
    // config.json's "nightLightExceptions": { "apps": [...], "fullscreen": true }. "apps": window classes
    // (`hyprctl clients`), as case-insensitive patterns (regular expressions); without "apps" the list
    // below. "fullscreen": any fullscreen window (a film in the browser, a game); false: only the apps.
    // A window counts while it's on screen: on a monitor's workspace or its open special workspace.
    // Watched only while a night-light rule warms the screen (Hyprland's window events, then one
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
    property string handPause: ""           // `ipc call rules pause`: the night rule's stamp it was paused in
    readonly property bool watching: on && nightRule !== null && kelvin(nightRule.rule.nightLight) > 0
    property bool scanned: false            // the windows read since watching started
    onExceptionAppsChanged: if (watching) scan.restart()       // config.json edited: look again
    onExceptFullscreenChanged: if (watching) scan.restart()
    onWatchingChanged: { scanned = false; if (watching) scan.restart(); else windowPause = "" }
    function updatePause() {
        const hand = handPause !== "" && handPause === stampOf(nightRule);
        if (!hand) handPause = "";
        const why = hand ? "by hand" : windowPause;
        if (why === nightPause) return;
        nightPause = why;
        checkNight(Date.now());
    }
    onWindowPauseChanged: updatePause()
    onHandPauseChanged: updatePause()
    onNightRuleChanged: updatePause()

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
                } catch (e) { console.warn("rules: reading the windows:", e) }
            }
        }
    }
    // the rules let go of the night light (switched off, its rules gone): normal again if they'd warmed it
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
                if (text.trim() === "ok") { root.nightStamp = night.stamp; console.log(`rules: night light ${night.command.slice(2).join(" ")}`); later.restart() }
                else root.warnOnce(`the night light needs hyprsunset running (hyprctl said: ${text.trim()}); trying again`);
            }
        }
    }

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    StateFile {         // what the rules last applied (the theme's is in Theme.qml's state)
        id: stateFile
        name: "rules.json"
        onLoaded: { root.stateRead = true; later.restart() }
        onLoadFailed: { root.stateRead = true; later.restart() }
        JsonAdapter {
            id: state
            property string dndStamp: ""
            property var setStamps: ({})        // "set": type → the stamp last applied
        }
    }
    property bool stateRead: false

    // `ipc call rules now`: what the rules say now ("dark until 15:02 (rule 2) · …"), "no rule now",
    // "off" ("rulesAuto": false) or "no rules"
    IpcHandler {
        target: "rules"
        function now(): string {
            root.check();
            if (!root.available) return "no rules";
            if (!root.on) return "off";
            const say = (c, what) => c ? `${what(c.rule)} until ${DateTime.time(c.end)} (rule ${c.index + 1})` : "";
            const parts = [say(root.current, r => r.variant ?? r.theme),
                           say(root.dndRule, r => `dnd ${r.dnd === true ? "on" : "off"}`),
                           say(root.nightRule, r => `night light ${root.kelvin(r.nightLight) || "off"}` + (root.nightPause ? ` paused (${root.nightPause})` : "")),
                           ...Object.keys(root.setRules).map(t => say(root.setRules[t], r => `${t} ${r.set[t]}`)),
                           say(root.wallRule, r => `wallpaper ${r.wallpaper}`)].filter(s => s);
            parts.push(`(${root.season(new Date())}${root.weatherNow ? ", " + root.weatherNow : ""})`);
            return parts.length ? parts.join(" · ") : "no rule now";
        }
        // the night light to normal colours until it's called again or its rule's time ends
        // (a keybind for colour work the window list doesn't know); "paused" / "back" / "no night light now"
        function pause(): string {
            if (!root.watching) return "no night light now";
            root.handPause = root.handPause ? "" : root.stampOf(root.nightRule);
            return root.handPause ? "paused" : "back";
        }
    }
    property var warned: ({})
    function warnOnce(text) { if (!warned[text]) { warned[text] = true; console.warn(`config.json rules: ${text}`) } }

    // every half minute while on (a wake from suspend shows up at the next one); and when the rules,
    // the place or the switch change
    Timer { interval: 30000; running: root.on; repeat: true; triggeredOnStart: true; onTriggered: root.check() }
    Timer { id: later; interval: 300; onTriggered: root.check() }
    onRulesChanged: later.restart()
    onOnChanged: later.restart()
    onLatChanged: later.restart()
    // an answer came, or who takes what changed (the weather changed; a do-not-disturb taker came): check again
    Connections {
        target: Share
        function onChangesChanged() {
            const w = root.weatherNow + JSON.stringify(root.weatherHours), ev = JSON.stringify(root.eventsToday);
            root.weatherHeard();
            root.eventsHeard();
            if (root.weatherNow + JSON.stringify(root.weatherHours) !== w || JSON.stringify(root.eventsToday) !== ev || root.on && (state.dndStamp !== root.stampOf(root.dndRule)
                    || root.setTypes.some(t => (state.setStamps?.[t] ?? "") !== root.stampOf(root.setRules[t] ?? null)))) later.restart();
        }
    }
}
