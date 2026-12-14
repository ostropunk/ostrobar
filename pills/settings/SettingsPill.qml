import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.UPower
import qs.elements

// Settings for the whole bar, as a pill for any PillBox:
//   tab   : ⚙
//   hover : a card with the themes (a row per scheme, a chip per variant, in its own colours) and the
//           automations switch; click pins it. "All settings →": a big panel with every section (the theme
//           with its wallpaper and pointer, look, bar, dates, units, pills, apps, automations; Settings.qml for its commands)
// A choice is written into config.json (Config.setValue, setMembers: only that entry), so the file always says what's on, and
// the bar follows it like after any edit of the file. Sizes go into its "look", over the theme's;
// while a slider moves, the bar shows it at once (Theme.lookPreview) and the file is written when
// it stops.
CardPill {
    id: root
    accessibleName: Language.t("settings.settings")      // for screen readers

    readonly property int rowHeight: Theme.px(30)
    // the themes (a folder per scheme in themes/, a file per variant) and the languages (languages/;
    // adding one: languages/README.md): Catalog.qml lists them, again each time the card opens
    readonly property int themeCount: Catalog.schemes.length

    // the sizes the card offers: config.json's "look" keys (Theme.size), with their slider's range
    readonly property var lookRows: [
        // (ranges: Theme.lookRanges, the same the bar holds config.json's values to)
        { key: "scale",      label: "settings.option.scale",         unit: "%",  step: 5, def: 100 },
        { key: "animation",  label: "settings.motion_duration",    unit: "ms", step: 10, def: 280, motion: true },
        { key: "radius",     label: "settings.option.radius",  unit: "px", step: 1, def: 5 },
        { key: "cardRadius", label: "settings.option.cardRadius", unit: "px", step: 1, def: 12 },
        { key: "boxGap",     label: "settings.option.boxGap",  unit: "px", step: 1, def: 4 },
        { key: "panelGap",   label: "settings.option.panelGap",    unit: "px", step: 1, def: 14 },
        { key: "opacity",    label: "settings.option.opacity",   unit: "%",  step: 5, def: 100 }
    ]
    // a size being changed: shown at once, written to config.json once it rests
    property var pending: ({})
    function preview(key, v) {
        pending = Object.assign({}, pending, { [key]: v });
        Theme.lookPreview = pending;
        writeTimer.restart();
    }
    function commit() {
        writeTimer.stop();
        if (!Object.keys(pending).length) return;
        Config.setMembers("look", pending);     // only the sizes changed: the rest of "look" stays as written
        pending = ({});
        Theme.lookPreview = ({});
    }
    function dropPreview(key) {   // forget a value that was only being tried (Esc in a field)
        const p = Object.assign({}, pending);
        delete p[key];
        pending = p;
        Theme.lookPreview = p;
        if (!Object.keys(p).length) writeTimer.stop();
    }
    function resetSize(key) {   // back to the theme's
        commit();
        Config.setMembers("look", { [key]: null });
    }
    Timer { id: writeTimer; interval: 700; onTriggered: root.commit() }
    // a slider or a number field used on a card that's only hovered: pin it (hover would close it
    // mid-drag) and take the keyboard with it. Only then: once pinned, the card's click-outside
    // grab is up, and claiming would pause it, which hands the keyboard back to the last window.
    function pinForInput() { if (!pinned) { pin(); claimKeyboard() } }
    // (closed while waiting for a key to bind: the next key is the bar's again)
    onOpenChanged: if (!open) { commit(); fontPicking = ""; if (openDrop) openDrop.close(); if (keyWaiting) { KeyMap.listen(null); keyWaiting = "" } } else { Catalog.refresh(); if (!fontList.running) fontList.running = true }

    // ── fonts (config.json "fonts"): the installed families, read when the card opens ──
    property var families: []           // every family (fc-list : family)
    property var monoFamilies: []       // the monospaced ones
    // the bar's own font must have its icons (Nerd Font glyphs, which Qt doesn't take from another
    // font): one from each range the icons use (Seti, Font Awesome, Material Design)
    property var iconFamilies: []
    property string fontPicking: ""     // the row whose list is open: "bar" | "desktop" | "monospace"
    readonly property var fontRows: [
        { key: "bar",       label: "settings.option.bar",       theme: Theme.theme.font?.family ?? "" },
        { key: "desktop",   label: "settings.option.desktop",      theme: Theme.theme.desktop?.font?.family ?? "" },
        { key: "monospace", label: "settings.option.monospace", theme: Theme.theme.desktop?.font?.monospace ?? Theme.theme.desktop?.font?.family ?? "" }
    ]
    function setFont(key, family) {   // "" = the theme's
        Config.setMembers("fonts", { [key]: family || null });
        fontPicking = "";
    }
    Process {
        id: fontList
        // all families, the monospaced ones (spacing 100), the ones with the icons; "--" between
        command: ["sh", "-c", "f='%{family[0]}\\n'; fc-list --format \"$f\" | sort -u; echo --; "
                  + "fc-list :spacing=100 --format \"$f\" | sort -u; echo --; fc-list ':charset=ee27 f001 f0f36' --format \"$f\" | sort -u"]
        stdout: StdioCollector {
            onStreamFinished: {
                const [all, mono, icons] = text.split("\n--\n");
                const clean = t => (t ?? "").split("\n").map(l => l.trim()).filter(l => l);
                root.families = clean(all);
                root.monoFamilies = clean(mono);
                root.iconFamilies = clean(icons);
            }
        }
    }

    peekWidth: Theme.card("S")
    // what changed in what's installed (Installs): apps that could follow the theme, pills whose
    // packages are gone; a dot on ⚙, rows in the card with the same choices as the notifications
    readonly property var newApps: Installs.apps
    readonly property var brokenPills: Installs.pills
    peekHeight: peek ? peek.cardHeight : Theme.px(300)       // (from the card's rows: peekView)

    // ── a pill's places on the screen ("placeable"), set by hand: the editor over every screen, at the
    // pill's root (the card closes as it takes the keyboard); what it gives back goes into config.json ──
    property var placing: null      // { type, key, place, records }
    function placeOnScreen(type, key, place, records) { placing = { type: type, key: key, place: place ?? {}, records: records } }
    LazyLoader {
        active: root.placing !== null
        source: Quickshell.shellPath("elements/PlaceOnScreen.qml")     // (by path: a new file in an update)
        onItemChanged: if (item && root.placing) {
            const p = root.placing;
            item.cardWidth = Theme.px(p.place.width ?? 380);
            item.cardHeight = Theme.px(p.place.height ?? 64);
            item.onBarValue = p.place.onBar ?? "";
            item.records = p.records;
            item.done.connect(list => { Config.setPill(p.type, { [p.key]: list }); root.placing = null });
            item.cancelled.connect(() => { root.placing = null });
        }
    }

    // ── All settings: a big panel with every section (the card's tabs and the set-once ones) ──
    // Opened by the card's "All settings" or `ipc call settings open`; a click on ⚙ pins the card.
    property bool allSettings: false
    property string section: "theme"
    readonly property var sections: [
        { key: "theme",    label: Language.t("settings.theme"),    icon: "moon",        page: themeFullPage },
        { key: "editor",   label: Language.t("settings.editor_your_own_theme"), icon: "palette", page: editorPage },
        { key: "look",     label: Language.t("settings.look"),     icon: "monitor",     page: lookPage },
        { key: "access",   label: Language.t("settings.accessibility"), icon: "accessibility", page: accessPage },
        { key: "captures", label: Language.t("settings.captures"), icon: "record",      page: capturesPage },
        { key: "bar",      label: Language.t("settings.bar"),      icon: "window",      page: barPage },
        { key: "keys",     label: Language.t("settings.keyboard_shortcuts"), icon: "keyboard", page: keysPage },
        { key: "dateTime", label: Language.t("settings.date_and_time"), icon: "calendar",    page: dateTimePage },
        { key: "units",    label: Language.t("settings.units"),    icon: "temperature", page: unitsPage },
        { key: "pills",    label: Language.t("settings.pills"),    icon: "app",         page: pillsPage },
        { key: "apps",     label: Language.t("settings.apps_in_the_theme"), icon: "star", page: appsPage },
        { key: "automations", label: Language.t("settings.automations"), icon: "clock",    page: automationsPage },
        { key: "privacy",  label: Language.t("settings.privacy"),  icon: "locked",      page: privacyPage }
    ]
    onSectionChanged: { if (full) full.sectionViewItem.contentY = 0; sayLater.restart() }
    // for screen readers: the section ("Utseende, avsnitt 2 av 9"), when it changes and when the panel opens
    function sectionSpoken() {
        return Language.t("settings.section_of", { label: currentSection.label, section: sections.findIndex(s => s.key === section) + 1, count: sections.length });
    }
    Timer {   // (a moment: ↑/↓ held goes through several)
        id: sayLater; interval: 120
        // (the bar's keyboard navigation says its own: the section's row)
        onTriggered: if (root.allSettings && root.mode === 2 && !(root.window?.navActive ?? false)) root.Accessible.announce(root.sectionSpoken(), Accessible.Assertive)
    }
    onAllSettingsChanged: if (allSettings) sayLater.restart()
    // Esc in a section (on a chip or a field): back to the list of sections; Esc there closes.
    // With the bar's keyboard navigation: back to the list, on the section you were in
    function navBack() {
        if (openDrop?.open) { const b = openDrop.button; openDrop.close(); return b }
        if (!allSettings || !window?.navItem || !inSection(window.navItem)) return false;
        return full?.sectionListItem ?? false;
    }
    function inSection(it) { const v = full?.sectionViewItem; if (!v) return false; for (; it; it = it.parent) if (it === v) return true; return false }
    readonly property var currentSection: sections.find(s => s.key === section) ?? sections[0]
    fullOn: allSettings
    fullStyle: "panel"
    panelAlign: "screen"     // big and centred, on its own: no bridge to ⚙
    fullWidth: Theme.card("XL")
    fullHeight: Math.min(Theme.px(720), (window?.screen?.height ?? 900) - Theme.barHeight - Theme.panelGap - Theme.panelMargin)
    function openAll(key) {
        if (key === "wallpaper") key = "theme";         // (its own section once: now the theme's)
        if (key && sections.some(s => s.key === key)) section = key;
        if (mode === 2 && allSettings) return;
        if (mode === 0) { allSettings = true; pin(); return }
        reopening = true;       // (the card closes only to open again as the panel)
        close();                // the card first: it goes, then the panel comes
        reopen.restart();
    }
    Timer { id: reopen; interval: 200; onTriggered: { root.allSettings = true; root.pin(); root.reopening = false } }
    // ── the apps that can follow the theme and are installed (install.py --apps --list), read while
    // their section is open and again after a change ──
    property var appList: []
    function readApps() { if (!appsProc.running) appsProc.running = true }
    Process {
        id: appsProc
        command: ["python3", Quickshell.shellPath("commands/install.py"), "--apps", "--list"]   // (not -I: it imports its neighbours)
        environment: ({ OSTROBAR_LANG: Language.lang })
        stdout: StdioCollector { onStreamFinished: { try { root.appList = JSON.parse(text) } catch (e) {} } }
    }
    Connections { target: Config; function onThemeAppsChanged() { if (root.fullShown && root.section === "apps") root.readApps() } }
    Connections { target: Installs; function onAppsChanged() { if (root.fullShown && root.section === "apps") root.readApps() } }
    // the names the bar gives the ones that aren't a program of their own
    function appTitle(a) {
        return ({ gtk: Language.t("settings.gtk_apps"), qt: Language.t("settings.qt_and_kde_apps"), hyprlock: Language.t("settings.the_lock_screen_hyprlock"),
                  wallpaper: Language.t("settings.the_wallpaper_hyprpaper"), sddm: Language.t("settings.the_login_screen_sddm") })[a.app] ?? a.title;
    }
    // on: an app that reads the theme through a line in its own config and hasn't got it gets it, the
    // login screen its SDDM theme (a terminal shows install.py doing it, sudo for SDDM); off: its own
    // colours again (the login screen: its theme taken out, the one before back)
    // (a terminal: the panel closes, so the terminal gets the keyboard; Hyprland gives a new window
    // focus only while no layer holds it)
    // (one that needs setting up asks first, under its row: askApp; Set up then runs the installer)
    property string askApp: ""
    // (on: true / false, or "setup": Set up pressed under it)
    function setApp(a, on) {
        if (on === true && a.line && !a.hooked) { askApp = a.app; return }
        askApp = "";
        if (on === "setup") { root.close(); Installs.setUp([a.app]) }
        else if (!on && a.app === "sddm" && a.hooked) { root.close(); Installs.removeLoginScreen() }
        else Config.setMembers("themeApps", { [a.app]: on });
    }
    Connections { target: Installs; function onSetUpDone() {     // (the panel may be closed: read for its next opening)
        if (root.section === "apps") root.readApps();
        if (root.section === "access") root.readAccess();
    } }

    // ── the accessibility aids the installer sets up (install.py --access --status: the ones set up now);
    // "Choose and set up" runs install.py --access in a terminal. The labels are the installer's ──
    readonly property var accessNeeds: [
        { key: "screenReader", label: "settings.option.screenReader" },
        { key: "zoom",         label: "settings.option.zoom" },
        { key: "largeText",    label: "settings.option.largeText" },
        { key: "highContrast", label: "settings.option.highContrast" },
        { key: "reduceMotion", label: "settings.option.reduceMotion" },
        { key: "bigCursor",    label: "settings.option.bigCursor" },
        { key: "osk",          label: "settings.option.osk" }
    ]
    property var accessOn: []
    function readAccess() { if (!accessProc.running) accessProc.running = true }
    Process {
        id: accessProc
        command: ["python3", Quickshell.shellPath("commands/install.py"), "--access", "--status"]
        stdout: StdioCollector { onStreamFinished: { try { root.accessOn = JSON.parse(text).on } catch (e) {} } }
    }

    // the card (hover, a click on ⚙) is the quick one: back to it once the panel has gone
    Timer { id: backToCard; interval: 400; onTriggered: root.allSettings = false }
    onModeChanged: {
        if (mode === 0) { if (!reopen.running) backToCard.restart() }
        else backToCard.stop();
        if (mode === 1) allSettings = false;
    }
    onClicked: if (mode === 0) { reopen.stop(); allSettings = false }
    Connections {
        target: Settings
        function onOpenRequested(key) { if (root.here) root.openAll(key) }
        function onToggleRequested() { if (root.here) { if (root.mode === 2 && root.allSettings) root.close(); else root.openAll("") } }
        function onCloseRequested() { if (root.here && root.allSettings) root.close() }
    }
    onKeyPressed: e => {
        if (!allSettings || mode !== 2 || !full) return;
        const sectionView = full.sectionViewItem;
        if (e.key === Qt.Key_Escape && inSection(sectionView.Window.activeFocusItem)) {
            root.focusCard();           // off the chip, back on the panel: ↑/↓ change the section again
            sayLater.restart();
            e.accepted = true;
            return;
        }
        // in the section (a chip, a field): ↑/↓ go back and forth like Shift+Tab / Tab
        if ([Qt.Key_Up, Qt.Key_Down].includes(e.key) && inSection(sectionView.Window.activeFocusItem)) {
            const next = sectionView.Window.activeFocusItem.nextItemInFocusChain(e.key === Qt.Key_Down);
            if (next && inSection(next)) next.forceActiveFocus(e.key === Qt.Key_Down ? Qt.TabFocusReason : Qt.BacktabFocusReason);
            e.accepted = true;
            return;
        }
        const i = sections.indexOf(currentSection);
        if (e.key === Qt.Key_Down || e.key === Qt.Key_J && Config.keyboardVim) { section = sections[Math.min(sections.length - 1, i + 1)].key; e.accepted = true }
        else if (e.key === Qt.Key_Up || e.key === Qt.Key_K && Config.keyboardVim) { section = sections[Math.max(0, i - 1)].key; e.accepted = true }
        else if (e.key === Qt.Key_PageDown || e.key === Qt.Key_PageUp) {     // the section, a page at a time
            const v = sectionView, step = (e.key === Qt.Key_PageDown ? 1 : -1) * (v.height - 60);
            v.contentY = Math.max(0, Math.min(v.contentHeight - v.height, v.contentY + step));
            e.accepted = true;
        }
    }
    property bool sureReset: false      // "Reset to defaults": a second click within a few seconds
    Timer { id: unsureReset; interval: 4000; onTriggered: root.sureReset = false }
    tabInset: Theme.px(10)
    tab: Glyph {
        id: gear
        y: Math.round((parent.height - implicitHeight) / 2)
        text: Theme.icon("settings")
        color: root.open ? Theme.accent : root.tabHovered ? Theme.buttonText : Theme.text
        Behavior on color { ColorAnimation { duration: Theme.ms(150) } }
        Rectangle {     // something waits in the card (an app that could follow the theme)
            visible: root.newApps.length > 0 || root.brokenPills.length > 0
            width: Theme.px(6); height: Theme.px(6); radius: Theme.px(3)
            x: gear.implicitWidth - Theme.px(3); y: Theme.px(1)
            color: Theme.accent
        }
    }

    // a row of chips for one entry of a top-level object in config.json ("dateTime": { "clock" }):
    // [value, label] each. `language`: the value the language and place give when it's not set
    // (marked *, and on while nothing is set); choosing it, or the default's value, takes the
    // entry out of your file again, so it follows the language
    // one of several for a member of a config group ("dateTime": "clock"), as a drop-down in a FormRow;
    // the language's own choice marked "*" and kept out of the config. `ownKey`: a choice that writes
    // nothing itself but shows a field for a value of your own (the row under it, while `ownShown`)
    component Choices: DropDown {
        id: ch
        property string group
        property string key
        property var choices: []
        property var language: undefined
        property var sameAs: ({})          // a value without a choice of its own → the choice that looks the same
        property string ownKey: ""
        property bool ownPicked: false
        readonly property var current: { const g = Config.data[group]; return g && typeof g === "object" ? g[key] ?? "" : "" }
        readonly property bool ownShown: ownKey !== "" && (ownPicked || current !== "" && sameAs[current] === undefined && !choices.some(c => c[0] === current))
        function choose(v) {
            if (ownKey && v === ownKey) { ownPicked = true; return }
            ownPicked = false;
            const d = Config.defaults[group]?.[key];
            Config.setMembers(group, { [key]: v === d || v === language ? null : v });
        }
        host: root; navId: group + "-" + key
        options: choices.map(c => [c[0], c[1] + (c[0] === language ? " *" : "")])
        value: ownShown ? ownKey : current === "" && language !== undefined ? language : (sameAs[current] ?? current)
        onChosen: v => choose(v)
    }
    component Gap: Item { width: Theme.px(1); height: Theme.px(14) }
    // a small text field: Enter or leaving it hands over what's typed (`done`), Esc puts it back
    component Field: SettingsField { onEscaped: root.focusCard() }
    // the drop-down that was picked from (DropDown.qml): the keyboard goes back to it
    // (not `navBack`: that's the Esc function above, which a property of the same name hid: Esc went to the bar)
    property Item navBackItem: null
    property string navBackId: ""
    // a drop-down's list open (DropDown.qml): over the page in dropLayer (the open view's top layer);
    // the keyboard stays in it (navModal, Bar.qml) and lands on its current choice; Esc closes it
    property Item openDrop: null
    readonly property Item dropLayer: view?.dropLayerItem ?? null
    readonly property Item navModal: openDrop?.open ? openDrop.listItem : null
    readonly property var navFocusHint: openDrop?.open ? openDrop.focusItem : navBackItem && navBackItem.visible ? navBackItem : null
    Timer { id: navBackGone; interval: 600; onTriggered: { root.navBackItem = null; root.navBackId = "" } }     // (only for the pick itself)
    // the automations card's left column: as wide as its longest label in the bar's language
    FontMetrics { id: autoLabels; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
    readonly property real autoLabelWidth: Math.max(Theme.px(70), ...[Language.t("settings.when"), Language.t("settings.starts"), Language.t("settings.ends"),
        Language.t("settings.repeats"), Language.cap(Language.t("settings.interval")), Language.cap(Language.t("settings.first_day")),
        Language.cap(Language.t("settings.last_day")), Language.t("settings.weather"), Language.t("settings.temperature"), Language.t("settings.theme"), Language.t("settings.variant"),
        Language.cap(Language.t("settings.night_light")), Language.t("settings.wallpaper"), Language.t("settings.app"),
        Language.t("settings.launch"), Language.t("settings.bar_mode")].map(w => autoLabels.advanceWidth(w))) + Theme.space(4)
    property real formLabelWidth: Theme.px(126)       // the open page's (its Loader sets it)
    // the widest `labelWant` under `it` (its rows' names; a binding on it follows rows that come and go)
    function widestLabel(it) {
        if (!it) return 0;
        let w = typeof it.labelWant === "number" ? it.labelWant : 0;
        for (const c of it.children) w = Math.max(w, widestLabel(c));
        return w;
    }
    function navBackTo(item, id) { navBackItem = item; navBackId = id; navBackGone.restart() }
    // one setting of a pill: on/off chips, or a field (a text, a number, a list as "a, b");
    // an object (a stop …) is shown, set elsewhere (its card, its setup)
    component PillSetting: Column {
        id: ps
        readonly property string cardLayout: "list"
        property string pillType
        property string key
        property var fallback
        property var own                    // undefined: not set, the default is on
        property string note
        property var options: []            // [[value, what]] the comments list: chips instead of a field
        property var unusedWith: v => []    // the settings a value leaves without use (taken out with it)
        property var place: null            // places on the screen ("placeable"): { width, height, onBar }
        // its words from the pill's languages/ (Language.pillSetting); a pill not there yet: the key
        // and its Config.json comment, the listed values as they are
        // (label, labelNote: a setting the bar gives every pill, worded by the settings pill: opensAs)
        property string label: ""
        property string labelNote: ""
        readonly property string name: label || Language.pillSetting(pillType, key, "") || key
        readonly property string said: labelNote || Language.pillSetting(pillType, key, "note")
        readonly property bool worded: said !== ""
        function optionName(o) { return Language.pillSetting(pillType, key, "option." + Language.optionKey(o[0])) || o[2] || o[0] || Language.t("settings.empty") }
        function optionNote(o) { return Language.pillSetting(pillType, key, "option." + Language.optionKey(o[0]) + ".note") || (label ? o[1] : "") }
        readonly property bool isSet: own !== undefined
        readonly property var value: isSet ? own : fallback
        // (a list of objects, as the notification streams: shown by their names, set in config.json)
        readonly property bool records: fallback && typeof fallback === "object" && typeof fallback.length === "number"
                                        && Array.from(fallback).concat(Array.from(value ?? [])).some(x => x && typeof x === "object")
        readonly property string kind: typeof fallback === "boolean" ? "bool" : typeof fallback === "number" ? "number"
                                     : records ? "object"
                                     : fallback && typeof fallback === "object" && typeof fallback.length === "number" ? "list" : fallback !== null && typeof fallback === "object" ? "object" : "text"
        // (a list arrives as a QML sequence, not an Array: Array.from)
        function shown(v) { return kind === "list" ? Array.from(v ?? []).join(", ") : records ? Array.from(v ?? []).map(x => x?.name ?? "…").join(", ") : kind === "object" ? (v?.name ?? JSON.stringify(v)) : String(v ?? "") }
        function write(v) {
            const same = JSON.stringify(v) === JSON.stringify(kind === "list" ? Array.from(fallback) : fallback);
            if (same && !isSet) return;
            const changes = { [key]: same ? null : v };
            for (const k of unusedWith(v)) changes[k] = null;
            Config.setPill(pillType, changes);
        }
        function fromText(t) {
            t = t.trim();
            if (kind === "number") { const n = Number(t); return t === "" || isNaN(n) ? undefined : n }
            if (kind === "list") {
                const items = t ? t.split(",").map(x => x.trim()).filter(x => x) : [];
                if (!Array.from(fallback).some(x => typeof x === "number")) return items;
                // numbers: one that isn't (a typo) keeps what was set, as a number field does (it saved null)
                const nums = items.map(Number);
                return nums.some(isNaN) ? undefined : nums;
            }
            return t;
        }
        Item {
            width: ps.width; height: Theme.px(30)
            Text {
                x: Theme.px(8); width: Theme.px(150); anchors.verticalCenter: parent.verticalCenter
                elide: Text.ElideRight
                text: ps.name
                color: ps.isSet ? Theme.text : Theme.textSoft
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            DropDown {      // one of the listed values (a label of its own: opensAs' "its own")
                x: Theme.px(164); anchors.verticalCenter: parent.verticalCenter
                visible: ps.kind === "text" && ps.options.length > 0
                host: root; label: ps.name; navId: "pill-" + ps.pillType + "-" + ps.key
                options: ps.options.map(o => [o[0], ps.optionName(o)])
                value: ps.value
                onChosen: v => ps.write(v)
            }
            OnOff {
                x: Theme.px(164); anchors.verticalCenter: parent.verticalCenter
                visible: ps.kind === "bool"
                name: ps.name
                on: ps.value === true
                onTurned: v => ps.write(v)
            }
            Rectangle {
                visible: ps.kind !== "bool" && !(ps.kind === "text" && ps.options.length > 0)
                x: Theme.px(164); width: parent.width - x - Theme.px(28); height: Theme.px(24); radius: Theme.px(6)
                anchors.verticalCenter: parent.verticalCenter
                color: ps.kind === "object" ? "transparent" : Theme.bgRaised
                border.width: Theme.px(1); border.color: field.activeFocus ? Theme.accent : "transparent"
                TextInput {
                    id: field
                    Accessible.name: ps.name
                    Accessible.ignored: !visible
                    anchors.fill: parent; anchors.leftMargin: Theme.space(2); anchors.rightMargin: Theme.space(2)
                    verticalAlignment: TextInput.AlignVCenter
                    clip: true
                    readOnly: ps.kind === "object"
                    activeFocusOnTab: !readOnly
                    selectByMouse: true
                    color: ps.kind === "object" ? Theme.textSoft : Theme.text; selectionColor: Theme.bgSelect
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    text: ps.isSet ? ps.shown(ps.own) : ""
                    Text {      // not set: the default, faint (set to nothing: "(empty)")
                        anchors.verticalCenter: parent.verticalCenter
                        visible: !field.text && !field.activeFocus
                        text: ps.isSet ? Language.t("settings.empty") : ps.shown(ps.fallback) || Language.t("settings.empty")
                        color: Theme.textFaint
                        font: field.font
                    }
                    function apply() {
                        if (readOnly) return;
                        const v = ps.fromText(text);
                        if (v === undefined) { text = ps.isSet ? ps.shown(ps.own) : ""; return }
                        if (text.trim() === "" && ps.kind !== "text") { ps.write(ps.fallback); return }
                        if (text.trim() === "" && !ps.isSet) return;
                        ps.write(v);
                    }
                    Keys.onReturnPressed: e => { apply(); root.takeFocus(); e.accepted = true }
                    Keys.onEnterPressed: e => { apply(); root.takeFocus(); e.accepted = true }
                    Keys.onEscapePressed: e => { text = ps.isSet ? ps.shown(ps.own) : ""; root.focusCard(); e.accepted = true }
                    onActiveFocusChanged: if (!activeFocus) apply()
                }
            }
            Text {   // back to the default
                anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
                anchors.verticalCenter: parent.verticalCenter
                visible: ps.isSet && ps.kind !== "object"
                text: "↺"
                color: rs.containsMouse ? Theme.accent : Theme.textDim
                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                MouseArea { id: rs; anchors.fill: parent; anchors.margins: -Theme.space(1); hoverEnabled: true
            readonly property bool a11ySpeaks: true; Accessible.role: Accessible.Button; Accessible.name: Language.t("settings.reset"); Accessible.ignored: !visible
                            cursorShape: Qt.PointingHandCursor; onClicked: Config.setPill(ps.pillType, { [ps.key]: null }) }
            }
        }
        Text {
            visible: ps.note !== "" || ps.worded || ps.kind === "object" || ps.options.length > 0
            x: Theme.px(164); width: ps.width - x - Theme.px(28)
            wrapMode: Text.WordWrap
            // worded: what it does (its values have names of their own), and its key in config.json;
            // else the listed values with what each is, then the rest of the comment
            text: (ps.worded ? [ps.said].concat(ps.options.filter(o => ps.optionNote(o)).map(o => `${ps.optionName(o)}: ${ps.optionNote(o)}`), [Language.t("settings.in_config_json", { key: ps.key })])
                             : ps.options.map(o => `${ps.optionName(o)}: ${o[1]}`).concat(ps.note ? [ps.note] : []))
                  .concat(ps.records ? [ps.place ? Language.t("settings.place_them_on_the_screen_below") : Language.t("settings.set_in_config_json_the_pill")] : ps.kind === "object" ? [Language.t("settings.set_in_its_card_or_its")] : []).join("\n")
            color: Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
            bottomPadding: Theme.space(1)
        }
        ActionButton {   // a place on the screen for each: dragged or moved with the keys
            visible: ps.place !== null
            x: Theme.px(164)
            label: Theme.icon("monitor") + "  " + Language.t("settings.place_on_the_screen")
            onClicked: root.placeOnScreen(ps.pillType, ps.key, ps.place, JSON.parse(JSON.stringify(Array.from(ps.value ?? []))))
        }
    }
    component Note: Text {      // a hint under a section; a stop of its own, so it's read too
        readonly property bool navStop: visible && text !== ""
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.StaticText
        Accessible.name: text.replace(/\s+·\s+/g, ", ")
        Accessible.ignored: !visible
        x: Theme.px(8); width: parent ? parent.width - Theme.px(16) : 0
        wrapMode: Text.WordWrap
        color: Theme.textFaint
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }

    component Label: Text {
        color: Theme.textFaint
        font.family: Theme.font; font.pixelSize: Theme.fs("small")
    }

    peekView: Component { Item {
        // its height, from its rows (the pill's peekHeight)
        readonly property real cardHeight: Theme.px(34) + (root.newApps.length ? Theme.px(22) + newAppsRow.height + Theme.px(14) : 0)
            + (root.brokenPills.length ? Theme.px(22) + pillsRow.height + Theme.px(14) : 0) + tabPage.height + Theme.px(10) + moreRow.height + Theme.px(12)
        width: root.peekWidth; height: root.peekHeight
        CardHeading {   // beside the box's tabs, centred on them
            pill: root
            text: Language.t("settings.settings")
        }
        CardList {      // the card's sections, one under the other (the keyboard: elements/CardNavigation.js)
            x: Theme.px(8); y: Theme.px(34)
            width: parent.width - Theme.px(16)
            spacing: 0

            // apps installed later (Installs): the same choices as its notification
            Label { visible: root.newApps.length > 0; leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.new_apps") }
            CardList {
                id: newAppsRow
                visible: root.newApps.length > 0
                height: visible ? implicitHeight : 0
                leftPadding: Theme.space(2)
                spacing: Theme.space(1.5)
                Text {      // a stop of its own: what Set up and Leave it out are about
                    readonly property bool navStop: visible
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    Accessible.ignored: !visible
                    width: root.peekWidth - Theme.px(40)
                    wrapMode: Text.WordWrap
                    text: Language.t("settings.can_follow_the_bar_s_theme", { names: Installs.names(root.newApps) })
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                CardRow {
                    Chip {
                        toggles: false      // an action: a screen reader doesn't say on/off
                        text: Language.t("settings.set_up")
                        Accessible.description: Language.t("settings.can_follow_the_bar_s_theme", { names: Installs.names(root.newApps) })   // what it's about
                        accent: Theme.accent
                        // a terminal: the card closes first, so it gets the keyboard
                        onClicked: { root.dismiss(); Installs.setUp(root.newApps.map(a => a.app)) }
                    }
                    Chip {
                        toggles: false      // an action: a screen reader doesn't say on/off
                        text: Language.t("settings.leave_it_out")
                        Accessible.description: Language.t("settings.can_follow_the_bar_s_theme", { names: Installs.names(root.newApps) })
                        onClicked: Installs.leaveOut(root.newApps.map(a => a.app))
                    }
                }
            }
            Item { visible: root.newApps.length > 0; width: Theme.px(1); height: Theme.px(14) }

            // pills on the bar whose packages are gone
            Label { visible: root.brokenPills.length > 0; leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.packages_gone") }
            CardList {
                id: pillsRow
                visible: root.brokenPills.length > 0
                height: visible ? implicitHeight : 0
                leftPadding: Theme.space(2)
                spacing: Theme.space(1.5)
                Text {      // a stop of its own: what Take it off and Keep it are about
                    readonly property bool navStop: visible
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text.replace(/\s+·\s+/g, ", ")
                    Accessible.ignored: !visible
                    width: root.peekWidth - Theme.px(40)
                    wrapMode: Text.WordWrap
                    text: Language.t("settings.not_installed_any_more", { packages: Installs.packages(root.brokenPills) }) + " · "
                          + Language.t("settings.needed_by", { pill_names: Installs.pillNames(root.brokenPills) })
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("body")
                }
                CardRow {
                    Chip {
                        toggles: false      // an action: a screen reader doesn't say on/off
                        text: Language.t("settings.take_it_off")
                        Accessible.description: Language.t("settings.needed_by", { pill_names: Installs.pillNames(root.brokenPills) }) + ", "
                                                + Language.t("settings.not_installed_any_more", { packages: Installs.packages(root.brokenPills) })
                        accent: Theme.warning
                        onClicked: Installs.pillsOff(root.brokenPills.map(p => p.pill))
                    }
                    Chip {
                        toggles: false      // an action: a screen reader doesn't say on/off
                        text: Language.t("settings.keep_it")
                        Accessible.description: Language.t("settings.needed_by", { pill_names: Installs.pillNames(root.brokenPills) }) + ", "
                                                + Language.t("settings.not_installed_any_more", { packages: Installs.packages(root.brokenPills) })
                        onClicked: Installs.keepPills(root.brokenPills.map(p => p.pill))
                    }
                }
            }
            Item { visible: root.brokenPills.length > 0; width: Theme.px(1); height: Theme.px(14) }

            // the quick part: the themes (everything else, set once, is in All settings)
            Loader {
                id: tabPage
                width: parent.width
                active: !root.fullShown
                sourceComponent: themePage
            }
            Item { width: Theme.px(1); height: Theme.px(10) }
            Item {
                id: moreRow
                width: parent.width; height: Theme.px(26)
                Chip { toggles: false;      // the big panel: every section
                    anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                    text: Language.t("settings.all_settings") + " →"
                    onClicked: root.openAll("")
                }
            }
        }
        readonly property Item dropLayerItem: peekDropLayer
        Item { id: peekDropLayer; anchors.fill: parent; z: 100 }   // a drop-down's list, over the card (DropDown.qml)
    } }

    // ───────── the pages of All settings (the first is the card's too) ─────────
    // Theme: a row per scheme, a chip per variant; the automations switch
    Component {
        id: themePage
        CardList {      // the themes, then the automations row
            width: parent ? parent.width : 0
            spacing: 0
            CardList {
                width: parent.width
                spacing: 0
                announcePosition: true      // "Everforest, 3 of 8"
                Repeater {
                    model: Catalog.schemes
                    // a row per scheme (a folder in themes/), with a chip per variant (a file in it)
                    delegate: Rectangle {
                        id: trow
                        required property string modelData      // the scheme's folder
                        readonly property string fileName: modelData
                        // its variants, in the order their files give ("order")
                        readonly property var variants: Catalog.variantsOf(fileName).map(v => v.variant)
                        function specOf(variant) { return Catalog.specs[`${fileName}/${variant}`] ?? {} }
                        readonly property bool current: Theme.name.startsWith(fileName + "/")
                        // the variant a click on the row picks: light or dark like the theme on now, else the first
                        readonly property string preferred: variants.find(v => (specOf(v).light === true) === Theme.light) ?? variants[0] ?? ""
                        property string hovered: ""             // a variant chip under the mouse: the swatch shows it
                        readonly property string shown: hovered || (current ? Theme.name.slice(fileName.length + 1) : preferred)
                        readonly property var spec: specOf(shown)
                        // a colour of the variant shown (not the theme on now): a palette name or a colour
                        function hue(key) { const v = spec.colors?.[key]; return v === undefined ? "transparent" : (spec.palette?.[v] ?? v) }
                        function choose(variant) { if (variant && Theme.name !== `${fileName}/${variant}`) Config.setValue("theme", `${fileName}/${variant}`) }

                        width: parent.width; height: root.rowHeight
                        radius: Theme.px(8)
                        color: tm.containsMouse || hovered ? Theme.bgRaised : "transparent"
                        // the keyboard: a row of the theme (its mouse area), then its variant chips
                        readonly property string cardLayout: "row"

                        // for screen readers: the theme, on or not (its variants are chips of their own)
                        readonly property bool a11ySpeaks: true
                        Accessible.role: Accessible.Button
                        Accessible.name: trow.specOf(trow.variants[0]).name ?? trow.fileName
                        Accessible.checkable: true
                        Accessible.checked: trow.current
                        Accessible.ignored: !visible
                        MouseArea {     // under the chips: the row picks a variant itself (preferred)
                            id: tm
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: if (!trow.current) trow.choose(trow.preferred)
                        }
                        // its colours: its background with its hues on it
                        Rectangle {
                            id: swatch
                            x: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                            width: Theme.px(58); height: Theme.px(18); radius: Theme.px(9)
                            color: trow.hue("bg")
                            border.width: Theme.px(1); border.color: trow.hue("border")
                            Behavior on color { ColorAnimation { duration: Theme.ms(120) } }
                            Row {
                                anchors.centerIn: parent
                                spacing: Theme.space(0.5)
                                Repeater {
                                    model: ["red", "yellow", "green", "aqua", "blue", "purple"]
                                    delegate: Rectangle {
                                        required property string modelData
                                        width: Theme.px(7); height: Theme.px(7); radius: Theme.px(4)
                                        color: trow.hue(modelData)
                                    }
                                }
                            }
                        }
                        Text {
                            x: swatch.x + swatch.width + Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                            text: trow.specOf(trow.variants[0]).name ?? trow.fileName
                            color: trow.current ? Theme.accent : Theme.text
                            font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: trow.current
                        }
                        Text {      // a scheme with one variant: no chips, a tick when it's on
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                            anchors.verticalCenter: parent.verticalCenter
                            visible: trow.current && trow.variants.length < 2
                            text: "✓"
                            color: Theme.accent
                            font.family: Theme.font; font.pixelSize: Theme.fs("body")
                        }
                        CardRow {
                            anchors.right: parent.right; anchors.rightMargin: Theme.space(1)
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: Theme.space(0.5)
                            visible: trow.variants.length > 1
                            Repeater {
                                model: trow.variants
                                delegate: Chip {
                                    required property string modelData
                                    text: trow.specOf(modelData).variant ?? modelData
                                    selected: Theme.name === `${trow.fileName}/${modelData}`
                                    accent: Theme.accent
                                    implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                    onClicked: trow.choose(modelData)
                                    HoverHandler {
                                        onHoveredChanged: if (hovered) trow.hovered = parent.modelData
                                                          else if (trow.hovered === parent.modelData) trow.hovered = ""
                                    }
                                }
                            }
                        }
                    }
                }
            }

            CardRow {   // only with automations in config.json ("automations"): follow them or not ("automationsOn")
                id: automationsRow
                visible: Automations.available
                topPadding: Theme.space(1)
                leftPadding: Theme.space(1.5)
                spacing: Theme.space(2)
                Chip {
                    id: automationsChip
                    text: Language.t("settings.follow_the_automations")
                    selected: Automations.on
                    accent: Theme.accent
                    onClicked: Automations.setOn(!selected)
                }
                Label {    // what they say now: wraps under itself when it's long (theme · dnd · night light)
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.verticalCenterOffset: parent.topPadding / 2
                    width: automationsRow.parent.width - automationsRow.leftPadding - automationsChip.width - automationsRow.spacing - Theme.px(6)
                    wrapMode: Text.WordWrap
                    text: Automations.on ? (Automations.status || Language.t("settings.no_automation_now")) : Language.t("settings.off_nothing_changes_by_itself")
                }
            }
        }
    }

    // Look: the sizes (a slider and an exact number each) and the fonts
    Component {
        id: lookPage
        CardList {
            spacing: 0
            width: parent ? parent.width : 0
            Label { visible: !root.fullShown; leftPadding: Theme.space(2); height: visible ? Theme.px(22) : 0; text: Language.t("settings.look") }   // All settings has it as its title
            // a size: its slider, the exact number, back to the theme's (one row of root.lookRows)
            Component {
                id: lookRow
                Item {
                    id: lrow
                    required property var modelData
                    readonly property string key: modelData.key
                    readonly property int from: Theme.lookRanges[key][0]
                    readonly property int to: Theme.lookRanges[key][1]
                    // the field's text as a number, if it is one (NaN otherwise)
                    readonly property real typed: /^\s*-?\d+\s*$/.test(field.text) ? parseInt(field.text) : NaN
                    readonly property bool typedOk: !isNaN(typed) && typed >= from && typed <= to
                    // Enter / leaving the field: keep what's typed, held to the range; nothing
                    // usable typed → back to the value that's on
                    function apply() {
                        if (isNaN(typed)) { field.text = current; return }
                        const v = Math.max(from, Math.min(to, typed));
                        root.preview(key, v);
                        root.commit();
                        field.text = v;
                    }
                    readonly property int current: Theme.size(key, modelData.def)
                    readonly property bool own: typeof Config.look[key] === "number"   // set in config.json
                    width: parent.width; height: root.rowHeight
                    onCurrentChanged: if (!field.activeFocus) field.text = current
                    readonly property real labelWant: lname.implicitWidth + Theme.px(4)

                    Text {
                        id: lname
                        x: Theme.px(8); width: root.formLabelWidth; anchors.verticalCenter: parent.verticalCenter
                        elide: Text.ElideRight
                        text: Language.t(lrow.modelData.label)
                        color: lrow.own ? Theme.text : Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    Slider {
                        x: Theme.px(12) + root.formLabelWidth; width: parent.width - x - Theme.px(98)
                        anchors.verticalCenter: parent.verticalCenter
                        from: lrow.from; to: lrow.to; stepSize: lrow.modelData.step
                        value: lrow.current
                        // for screen readers: what it sets and its value in words ("Size, 100 percent")
                        accessibleName: Language.t(lrow.modelData.label)
                        accessibleValue: Language.t(({ "%": "settings.unit.percent", ms: "settings.unit.milliseconds", px: "settings.unit.pixels" })[lrow.modelData.unit],
                                             { value: Math.round(value) })
                        onPressedChanged: if (pressed) root.pinForInput()
                        onMoved: v => root.preview(lrow.key, v)
                        onReleased: root.commit()
                    }
                    Rectangle {   // the exact number: type it, Enter (or leaving the field) keeps it
                        id: fieldBox
                        x: parent.width - Theme.px(92); width: Theme.px(44); height: Theme.px(22); radius: Theme.px(6)
                        anchors.verticalCenter: parent.verticalCenter
                        color: Theme.bgRaised
                        // red while what's typed is outside the range (Enter then uses the nearest end)
                        border.width: Theme.px(1)
                        border.color: field.activeFocus && field.text !== "" && !lrow.typedOk ? Theme.error
                                    : field.activeFocus ? Theme.accent : "transparent"
                        TextInput {
                            id: field
                            Accessible.name: Language.t(lrow.modelData.label)
                            Accessible.ignored: !visible
                            anchors.fill: parent; anchors.leftMargin: Theme.space(1); anchors.rightMargin: Theme.space(1.5)
                            verticalAlignment: TextInput.AlignVCenter
                            horizontalAlignment: TextInput.AlignRight
                            maximumLength: 6
                            selectByMouse: true
                            activeFocusOnTab: true
                            color: Theme.text; selectionColor: Theme.bgSelect
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            Component.onCompleted: text = lrow.current
                            onTextEdited: if (lrow.typedOk) root.preview(lrow.key, lrow.typed)
                            Keys.onReturnPressed: e => { lrow.apply(); e.accepted = true }
                            Keys.onEnterPressed: e => { lrow.apply(); e.accepted = true }
                            onActiveFocusChanged: if (!activeFocus && text !== String(lrow.current)) lrow.apply()
                            Keys.onEscapePressed: e => { root.dropPreview(lrow.key); text = lrow.current; root.focusCard(); e.accepted = true }
                        }
                        MouseArea {   // a click into it pins the card and takes the keyboard, then lets the field have it
                            anchors.fill: parent
                            cursorShape: Qt.IBeamCursor
                            onPressed: m => {
                                root.pinForInput();
                                if (!field.activeFocus) { field.forceActiveFocus(); field.selectAll() }
                                m.accepted = false;
                            }
                        }
                    }
                    Text {
                        x: fieldBox.x + fieldBox.width + Theme.px(4); anchors.verticalCenter: parent.verticalCenter
                        text: lrow.modelData.unit
                        color: Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    }
                    Text {   // back to the theme's value
                        anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
                        anchors.verticalCenter: parent.verticalCenter
                        visible: lrow.own
                        text: "↺"
                        color: rm.containsMouse ? Theme.accent : Theme.textDim
                        font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                        MouseArea { id: rm; anchors.fill: parent; anchors.margins: -Theme.space(1); hoverEnabled: true
            readonly property bool a11ySpeaks: true; Accessible.role: Accessible.Button; Accessible.name: Language.t("settings.reset"); Accessible.ignored: !visible
                                    cursorShape: Qt.PointingHandCursor; onClicked: root.resetSize(lrow.key) }
                    }
                }
            }
            Repeater { model: root.lookRows.filter(r => !r.motion); delegate: lookRow }

            // motion, its own part: on or reduced, and how long a movement takes (only while it moves)
            Item { width: Theme.px(1); height: Theme.px(14) }
            Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.motion") }
            FormRow {   // config.json "reduceMotion": no animation, nothing that moves by itself
                label: Language.t("settings.motion_mode")
                DropDown {
                    host: root; label: Language.t("settings.motion_mode"); navId: "look-motion"
                    options: [[false, Language.cap(Language.t("settings.animated"))], [true, Language.cap(Language.t("settings.reduced_nothing_moves"))]]
                    value: Theme.reduceMotion
                    onChosen: v => Config.setValue("reduceMotion", v ? true : null)
                }
            }
            Repeater { model: Theme.reduceMotion ? [] : root.lookRows.filter(r => r.motion); delegate: lookRow }
        }
    }

    // Bar: position, how cards open, the keyboard, the language, your config
    Component {
        id: barPage
        CardList {
            spacing: 0
            width: parent ? parent.width : 0
            // one setting a row (FormRow): a drop-down for one choice of several, OnOff for one you can leave out
            FormRow {   // where the bar's rows go (config.json "barEdge"); an edge's own rows stay where they are
                label: Language.t("settings.bar_position")
                DropDown {
                    host: root; label: Language.t("settings.bar_position"); navId: "bar-edge"
                    options: [["top", Language.t("settings.top")], ["bottom", Language.t("settings.bottom")], ["left", Language.t("settings.left")], ["right", Language.t("settings.right")]]
                    value: Config.barEdge
                    onChosen: v => Config.setValue("barEdge", v)
                }
            }
            FormRow {   // a side bar's width (config.json "barWidth"): only for a side bar
                id: widthRow
                visible: Config.barEdge === "left" || Config.barEdge === "right"
                readonly property string now: Config.data.barWidth === "wide" ? "wide" : "compact"
                label: Language.t("settings.bar_width")
                DropDown {
                    host: root; label: Language.t("settings.bar_width"); navId: "bar-width"
                    options: [["compact", Language.t("settings.compact")], ["wide", Language.t("settings.wide")]]
                    value: widthRow.now
                    onChosen: v => Config.setValue("barWidth", v)
                }
                Text {     // what that width holds
                    height: Theme.control; verticalAlignment: Text.AlignVCenter
                    text: widthRow.now === "wide" ? Language.t("settings.a_glyph_and_two_characters_or") : Language.t("settings.a_glyph_or_two_characters_a")
                    color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }
            FormRow {   // config.json "hoverPeek": resting on a pill opens its card, or only a click does
                label: Language.t("settings.cards_open")
                DropDown {
                    host: root; label: Language.t("settings.cards_open"); navId: "bar-hover"
                    options: [[true, Language.cap(Language.t("settings.on_hover"))], [false, Language.cap(Language.t("settings.on_click_only"))]]
                    value: Config.hoverPeek
                    onChosen: v => Config.setValue("hoverPeek", v)
                }
            }
            FormRow {   // what moving between the pills with the keyboard shows (config.json "keyboardPeek")
                label: Language.t("settings.keyboard_super_b")
                DropDown {
                    host: root; label: Language.t("settings.keyboard_super_b"); navId: "bar-keyboard"
                    options: [[false, Language.cap(Language.t("settings.focus_ring"))], [true, Language.cap(Language.t("settings.peek_at_the_card"))]]
                    value: Config.keyboardPeek
                    onChosen: v => Config.setValue("keyboardPeek", v)
                }
            }
            FormRow {   // where it starts (config.json "keyboardStart"; the default's value takes the entry out)
                label: Language.t("settings.starts_at")
                DropDown {
                    host: root; label: Language.t("settings.starts_at"); navId: "bar-start"
                    options: [["last", Language.cap(Language.t("settings.start.last"))], ["left", Language.cap(Language.t("settings.start.left"))], ["center", Language.cap(Language.t("settings.start.center"))], ["right", Language.cap(Language.t("settings.start.right"))]]
                    value: Config.keyboardStart
                    onChosen: v => Config.setValue("keyboardStart", v === "last" ? null : v)
                }
            }
            FormRow {   // config.json "keyboardVim": h / j / k / l as the arrows
                label: Language.t("settings.vim_keys_hjkl")
                OnOff { name: Language.t("settings.vim_keys_hjkl"); on: Config.keyboardVim; onTurned: v => { Config.setValue("keyboardVim", v); KeyMap.setVim(v) } }
            }
            FormRow {   // the bar's language: each by its own name ("Svenska"), from its file
                id: languageRow
                property var names: ({})
                Instantiator {
                    model: Catalog.languages
                    delegate: BarFile {
                        required property string modelData
                        path: Quickshell.shellPath(`languages/${modelData}.json`)
                        blockLoading: false
                        onLoaded: {
                            const spec = Config.parse(text(), {}, `languages/${modelData}.json`, this);
                            languageRow.names = Object.assign({}, languageRow.names, { [modelData]: spec.name ?? modelData });
                        }
                    }
                }
                label: Language.t("settings.language")
                DropDown {
                    host: root; label: Language.t("settings.language"); navId: "bar-language"
                    options: Catalog.languages.map(c => [c, languageRow.names[c] ?? c])
                    value: Language.lang
                    onChosen: v => Config.setValue("language", v)
                }
            }
            FormRow {   // the config file: open it, or start over from the defaults (it's backed up first)
                id: configRow
                label: Language.t("settings.your_config")
                Chip {
                    toggles: false      // an action: a screen reader doesn't say on/off
                    text: Language.t("settings.open")
                    accessibleName: Language.t("settings.your_config") + ": " + text
                    onClicked: { root.dismiss(); Config.openConfig() }
                }
                Chip {
                    toggles: false      // an action: a screen reader doesn't say on/off
                    text: root.sureReset ? Language.t("settings.sure_click_again") : Language.t("settings.reset_to_defaults")
                    accessibleName: Language.t("settings.your_config") + ": " + text
                    accent: Theme.warning
                    selected: root.sureReset
                    onClicked: {
                        if (!root.sureReset) { root.sureReset = true; unsureReset.restart(); return }
                        root.sureReset = false; Config.reset();
                    }
                }
            }
        }
    }

    // Date and time (config.json "dateTime"): set once, so only in All settings
    Component {
        id: dateTimePage
        CardList {
            spacing: 0
            id: dtp
            width: parent ? parent.width : 0
            property date now: new Date()
            Timer { interval: 20000; repeat: true; running: dtp.visible; onTriggered: dtp.now = new Date() }
            function cap(s) { return s ? s[0].toUpperCase() + s.slice(1) : s }
            // what a choice would look like, today
            function dateIn(v) { return DateTime.date(now, { date: v || "iso" }) }
            readonly property var presets: ["", "dmy", "mdy", "dots", "long", "language"]

            FormRow {
                label: Language.t("settings.clock")
                Choices {
                    label: Language.t("settings.clock")
                    group: "dateTime"; key: "clock"
                    language: /a/i.test(Language.locale.timeFormat(Locale.ShortFormat)) ? "12h" : "24h"
                    choices: [["24h", Language.t("settings.24_hour", { time: DateTime.time(dtp.now, { clock: "24h" }) })],
                              ["12h", Language.t("settings.12_hour", { time: DateTime.time(dtp.now, { clock: "12h" }) })]]
                }
            }
            FormRow {
                label: Language.t("settings.date")
                Choices {
                    id: dateChoices
                    label: Language.t("settings.date")
                    group: "dateTime"; key: "date"
                    // "" is ISO; the language's own short date only when it looks like none of the others (else
                    // the one it looks like is on while it is); then a pattern of your own
                    choices: dtp.presets.filter(v => v !== "language" || !dtp.presets.some(o => o !== v && dtp.dateIn(o) === dtp.dateIn(v)))
                                        .map(v => [v, dtp.dateIn(v)]).concat([["own", Language.cap(Language.t("settings.your_own"))]])
                    sameAs: ({ "language": dtp.presets.find(o => o !== "language" && dtp.dateIn(o) === dtp.dateIn("language")) })
                    ownKey: "own"
                }
            }
            FormRow {      // a pattern of your own: Qt's letters (d, ddd, M, MMM, yyyy …), only when it's chosen
                visible: dateChoices.ownShown
                label: Language.t("settings.your_own")
                Rectangle {
                    id: patternBox
                    width: Theme.px(170); height: Theme.control; radius: Theme.px(6)
                    color: Theme.bgRaised
                    border.width: Theme.px(1); border.color: pattern.activeFocus ? Theme.accent : "transparent"
                    TextInput {
                        id: pattern
                        Accessible.name: Language.t("settings.your_own")
                        Accessible.ignored: !visible
                        anchors.fill: parent; anchors.leftMargin: Theme.space(2); anchors.rightMargin: Theme.space(2)
                        verticalAlignment: TextInput.AlignVCenter
                        maximumLength: 40
                        selectByMouse: true
                        activeFocusOnTab: true
                        color: Theme.text; selectionColor: Theme.bgSelect
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        readonly property string own: dtp.presets.includes(dateChoices.current) ? "" : dateChoices.current
                        text: own
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            visible: !pattern.text && !pattern.preeditText
                            text: "ddd d MMM yyyy"
                            color: Theme.textFaint
                            font: pattern.font
                        }
                        function apply() { if (text.trim() !== own && text.trim()) dateChoices.choose(text.trim()) }
                        Keys.onReturnPressed: e => { apply(); root.takeFocus(); e.accepted = true }
                        Keys.onEnterPressed: e => { apply(); root.takeFocus(); e.accepted = true }
                        Keys.onEscapePressed: e => { text = own; root.focusCard(); e.accepted = true }
                        onActiveFocusChanged: if (!activeFocus) apply()
                    }
                }
                Text {      // what it gives
                    height: Theme.control; verticalAlignment: Text.AlignVCenter
                    visible: pattern.text.trim() !== ""
                    text: "→ " + Language.locale.toString(dtp.now, pattern.text.trim())
                    color: Theme.textSoft
                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
            }
            FormRow {
                label: Language.t("settings.week_starts_on")
                Choices {
                    label: Language.t("settings.week_starts_on")
                    group: "dateTime"; key: "weekStart"
                    language: ["sunday", "monday", "", "", "", "", "saturday"][Language.locale.firstDayOfWeek % 7] || "monday"
                    choices: [["monday", dtp.cap(Language.locale.dayName(1))],
                              ["sunday", dtp.cap(Language.locale.dayName(0))],
                              ["saturday", dtp.cap(Language.locale.dayName(6))]]
                }
            }
            FormRow {      // (the default's value takes the entry out)
                label: Language.t("settings.week_numbers_in_the_calendar")
                OnOff {
                    name: Language.t("settings.week_numbers_in_the_calendar")
                    on: DateTime.weekNumbers()
                    onTurned: v => Config.setMembers("dateTime", { weekNumbers: v === (Config.defaults.dateTime?.weekNumbers ?? true) ? null : v })
                }
            }
            Gap {}
            Note { text: "* " + Language.t("settings.the_default_for_the_chosen_language") }
            Note { text: Language.t("settings.a_pill_can_have_its_own") }
        }
    }

    // Units (config.json "units")
    Component {
        id: unitsPage
        CardList {
            spacing: 0
            width: parent ? parent.width : 0
            FormRow {
                label: Language.t("settings.temperature")
                Choices {
                    label: Language.t("settings.temperature")
                    group: "units"; key: "temperature"
                    language: Language.locale.measurementSystem === Locale.ImperialUSSystem ? "fahrenheit" : "celsius"
                    choices: [["celsius", Language.t("settings.celsius_c")],
                              ["fahrenheit", Language.t("settings.fahrenheit_f")]]
                }
            }
            Gap {}
            Note { text: "* " + Language.t("settings.the_default_for_the_chosen_language") }
            Note { text: Language.t("settings.a_pill_can_have_its_own") }
        }
    }

    // Privacy: your home rounded when it's sent (config.json "roundHome"), where your places are kept,
    // what the bar keeps about you (elements/Privacy.qml: the pills say) and forgetting all of it
    Component {
        id: privacyPage
        CardList {
            id: pv
            spacing: Theme.space(1)
            width: parent ? parent.width : 0
            property bool asking: false             // "Forget everything" clicked once: asks before it does
            FormRow {
                label: Language.t("settings.your_home_sent_to_a_service")
                DropDown {
                    host: root; label: Language.t("settings.your_home_sent_to_a_service"); navId: "privacy-home"
                    options: [[false, Language.t("settings.exactly")], [true, Language.t("settings.to_about_200_m")]]
                    value: Config.data.roundHome === true
                    onChosen: v => Config.setValue("roundHome", v ? true : null)
                }
            }
            Note { text: Language.t("settings.routes_and_place_searches_from_your") }
            // the bar's place: its own, or your home (config "location": "home": one keyring read, not two)
            FormRow {
                visible: Location.home !== null || Location.atHome
                label: Language.t("settings.the_bar_s_place")
                DropDown {
                    host: root; label: Language.t("settings.the_bar_s_place"); navId: "privacy-place"
                    options: [[false, Language.t("settings.a_place_of_its_own")], [true, Language.t("settings.your_home")]]
                    value: Location.atHome
                    onChosen: v => Location.setAtHome(v)
                }
            }
            Note {      // (a computer without a battery likely stays put)
                visible: Location.home !== null && !Location.atHome
                         && !UPower.devices.values.some(d => d.isLaptopBattery && d.isPresent)
                text: Language.t("settings.this_computer_has_no_battery_so")
            }
            Note {   // (none of yours set: nothing to say)
                visible: ["location", "home"].some(k => Config.own[k] !== undefined && Config.own[k] !== null)
                text: Config.data.location === "keyring" || Config.data.home === "keyring"
                    ? Language.t("settings.your_places_are_kept_in_the")
                    : Language.t("settings.your_places_are_kept_in_config")
            }
            Gap {}
            Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.what_the_bar_keeps_about_you") }
            Repeater {
                model: Privacy.list
                Note { required property var modelData; text: "•  " + modelData.what }
            }
            Note { text: Language.t("settings.your_settings_alarms_accounts_and_passwords") }
            CardRow {
                leftPadding: Theme.space(1.5)
                spacing: Theme.space(1.5)
                Chip {      // (the keyboard goes on to the question's answer, and back here from "keep it")
                    id: forgetChip
                    visible: !pv.asking
                    text: Theme.icon("trash") + "  " + Language.t("settings.forget_everything")
                    accessibleName: Language.t("settings.forget_everything_the_bar_keeps_about")
                    toggles: false
                    onClicked: { pv.asking = true; root.navBackTo(yesChip, "privacy-yes") }
                }
                Chip {
                    id: yesChip
                    visible: pv.asking
                    text: Theme.icon("trash") + "  " + Language.t("settings.yes_forget_it")
                    accessibleName: Language.t("settings.yes_forget_everything_it_can_t")
                    toggles: false
                    accent: Theme.urgent
                    selected: true
                    onClicked: { pv.asking = false; Privacy.forgetAll() }
                }
                Chip {
                    visible: pv.asking
                    text: Language.t("settings.keep_it")
                    toggles: false
                    onClicked: { pv.asking = false; root.navBackTo(forgetChip, "privacy-forget") }
                }
            }
            Note { visible: pv.asking; text: Language.t("settings.it_can_t_be_undone") }
            Gap {}
            Identity { id: identity }
            Note { text: Language.t("settings.what_the_bar_sends_and_to") }
            CardRow {
                leftPadding: Theme.space(1.5)
                Chip {
                    text: Language.t("settings.read_the_privacy_page")
                    toggles: false
                    // the page here, else (a slim install leaves docs/ out: nothing opened) on the project's site
                    onClicked: Quickshell.execDetached(["sh", "-c", '[ -f "$1" ] && exec xdg-open "$1"; [ -n "$2" ] && exec xdg-open "$2"',
                        "sh", Quickshell.shellPath("docs/reference/privacy.md"),
                        identity.projectPage ? identity.projectPage + "/blob/main/docs/reference/privacy.md" : ""])
                }
            }
        }
    }

    // Pills: each pill on the bar with settings, each setting with the help its <Name>Config.json
    // gives; written into the pill's entry on the bar (Config.setPill), its default taking it out again
    Component {
        id: pillsPage
        CardList {
            id: pp
            width: parent ? parent.width : 0
            spacing: Theme.space(1)
            // the pills on the bar that open a card (CardPill: they have a peek), each can open as a card or a panel
            readonly property var cardTypes: {
                Config.revision;
                const out = [];
                for (const b of root.window?.boxes ?? []) for (const s of b.tabs ?? []) if (s.peek !== undefined && !out.includes(s.objectName)) out.push(s.objectName);
                return out;
            }
            // how a card pill opens: the framework's setting (CardPill.opensAs), offered for each
            readonly property var opensAsOptions: [["", Language.t("settings.as_the_pill_does_it_some"), Language.t("settings.its_own")],
                                                   ["card", Language.t("settings.a_card_grown_out_of_its"), Language.t("settings.opens_as_card")],
                                                   ["panel", Language.t("settings.a_panel_below_the_bar"), Language.t("settings.opens_as_panel")]]
            // a bar on a side of some screen: every pill on the bar has "text on a side bar" (CardPill.sideText)
            readonly property bool sideBars: { Config.revision; return Quickshell.screens.some(s => Config.edgesFor(s.name).some(e => Config.sides.includes(e))) }
            // [{ type, props, defaults, notes, card, service, onBar }], the pills that have settings (a card pill:
            // opensAs at least; with a side bar, every pill on the bar) or services to keep without them
            // (config.json "services"): the bar's, then the ones kept for their services alone
            readonly property var pills: { Config.revision; const bar = Config.pillsOnBar();
                return bar.concat(Config.services.filter(s => !bar.some(p => p.type === s.type))).map(p => ({
                type: p.type, props: p.props, defaults: Config.pillSettings(p.type), notes: Config.pillSettingNotes(p.type), place: Config.pillPlaceable(p.type),
                when: Config.pillShownWhen(p.type), card: cardTypes.includes(p.type), sideText: Config.pillSideText(p.type),
                service: Config.pillService(p.type), onBar: bar.includes(p), extras: Config.pillExtras(p.type)
            })).filter(p => Object.keys(p.defaults).length || p.card || p.service || Object.keys(p.extras).length || (pp.sideBars && p.onBar)) }
            // a setting applies: no "shownWhen", or the settings it names have one of their values
            function applies(p, key) {
                const cond = p.when[key];
                return !cond || Object.keys(cond).every(o => [].concat(cond[o]).includes(p.props[o] ?? p.defaults[o]));
            }
            Note { text: Language.t("settings.each_pill_s_own_settings_wherever") }
            Gap {}
            Repeater {
                model: pp.pills
                delegate: Column {
                    id: pblock
                    required property var modelData
                    width: pp.width
                    spacing: Theme.space(0.5)
                    Text {
                        x: Theme.px(8); height: Theme.px(26); verticalAlignment: Text.AlignVCenter
                        text: Language.pillName(pblock.modelData.type) + (pblock.modelData.onBar ? "" : "  ·  " + Language.t("settings.background_services_only_not_on_the"))
                        color: Theme.accent
                        font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
                    }
                    // its services kept without it on the bar (config.json "services", elements/Services.qml)
                    Column {
                        id: svc
                        visible: !!pblock.modelData.service
                        width: pblock.width
                        readonly property bool kept: Config.isService(pblock.modelData.type)
                        Item {
                            width: svc.width; height: Theme.px(30)
                            Text {
                                x: Theme.px(8); width: Theme.px(150); anchors.verticalCenter: parent.verticalCenter
                                elide: Text.ElideRight
                                text: Language.t("settings.background_services")
                                color: svc.kept ? Theme.text : Theme.textSoft
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            Row {
                                x: Theme.px(164); anchors.verticalCenter: parent.verticalCenter
                                spacing: Theme.space(1.5)
                                Chip { text: Language.t("settings.kept_without_it"); selected: svc.kept; accent: Theme.accent
                                       accessibleName: Language.t("settings.add_only_the_background_services_of", { type: Language.pillName(pblock.modelData.type) })
                                       onClicked: Config.setService(pblock.modelData.type, true) }
                                Chip { text: pblock.modelData.onBar ? Language.t("settings.only_with_it_on_the_bar") : Language.t("settings.not_kept"); selected: !svc.kept; accent: Theme.accent
                                       accessibleName: Language.t("settings.background_services_of", { type: Language.pillName(pblock.modelData.type), value: text })
                                       onClicked: Config.setService(pblock.modelData.type, false) }
                            }
                        }
                        Text {
                            x: Theme.px(164); width: svc.width - x - Theme.px(28)
                            wrapMode: Text.WordWrap
                            text: Language.pillConfig(pblock.modelData.type, "gives", pblock.modelData.service?.gives) + "\n"
                                + (pblock.modelData.onBar ? Language.t("settings.kept_they_go_on_working_when")
                                                          : Language.t("settings.not_kept_they_stop_and_the"))
                            color: Theme.textFaint
                            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            bottomPadding: Theme.space(1)
                        }
                    }
                    // its extras: what it gives other pills, the automations and you; opt-in (config.json "extras")
                    Repeater {
                        model: Object.keys(pblock.modelData.extras)
                        delegate: Column {
                            id: xrow
                            required property string modelData
                            readonly property bool on: { Config.revision; return Config.extraOn(xrow.modelData) }
                            readonly property string says: Language.pillConfig(pblock.modelData.type, "extra." + xrow.modelData, pblock.modelData.extras[xrow.modelData])
                            width: pblock.width
                            Item {
                                width: xrow.width; height: Theme.px(30)
                                Text {
                                    x: Theme.px(8); width: Theme.px(150); anchors.verticalCenter: parent.verticalCenter
                                    elide: Text.ElideRight
                                    text: Language.t("settings.extra")
                                    color: xrow.on ? Theme.text : Theme.textSoft
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                }
                                Row {
                                    x: Theme.px(164); anchors.verticalCenter: parent.verticalCenter
                                    spacing: Theme.space(1.5)
                                    Chip { text: Language.t("settings.on"); selected: xrow.on; accent: Theme.accent
                                           accessibleName: Language.t("settings.extra_on", { says: xrow.says })
                                           onClicked: Config.setExtra(xrow.modelData, true) }
                                    Chip { text: Language.t("settings.off"); selected: !xrow.on; accent: Theme.accent
                                           accessibleName: Language.t("settings.extra_off", { says: xrow.says })
                                           onClicked: Config.setExtra(xrow.modelData, false) }
                                }
                            }
                            Text {
                                x: Theme.px(164); width: xrow.width - x - Theme.px(28)
                                wrapMode: Text.WordWrap
                                text: xrow.says
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                                bottomPadding: Theme.space(1)
                            }
                        }
                    }
                    PillSetting {   // card or panel: every card pill's, the user's choice
                        visible: pblock.modelData.card
                        width: pblock.width
                        pillType: pblock.modelData.type
                        key: "opensAs"
                        label: Language.t("settings.opens_as")
                        labelNote: Language.t("settings.how_it_opens_on_hover_and")
                        fallback: ""
                        own: pblock.modelData.props.opensAs
                        options: pp.opensAsOptions
                    }
                    PillSetting {   // its text on a side bar, or its glyph alone: every pill's, the user's choice
                        visible: pp.sideBars && pblock.modelData.onBar
                        width: pblock.width
                        pillType: pblock.modelData.type
                        key: "sideText"
                        label: Language.t("settings.text_on_a_side_bar")
                        labelNote: Language.t("settings.on_a_side_bar_its_text_too")
                        fallback: pblock.modelData.sideText
                        own: pblock.modelData.props.sideText
                    }
                    Repeater {
                        model: Object.keys(pblock.modelData.defaults).filter(k => pp.applies(pblock.modelData, k))
                        delegate: PillSetting {
                            required property string modelData
                            width: pblock.width
                            pillType: pblock.modelData.type
                            key: modelData
                            fallback: pblock.modelData.defaults[modelData]
                            own: pblock.modelData.props[modelData]
                            note: pblock.modelData.notes[modelData]?.note ?? ""
                            options: pblock.modelData.notes[modelData]?.options ?? []
                            place: pblock.modelData.place[modelData] ?? null
                            // set settings that stop applying with a new value of this one: [key]
                            unusedWith: v => Object.keys(pblock.modelData.when).filter(k => {
                                const c = pblock.modelData.when[k];
                                return c[modelData] !== undefined && pblock.modelData.props[k] !== undefined && ![].concat(c[modelData]).includes(v);
                            })
                        }
                    }
                    Gap {}
                }
            }
            Note { visible: pp.pills.length === 0; text: Language.t("settings.no_pill_on_the_bar_has") }

            // every other pill the bar has (pills/catalog.json): what it does, what it needs, and
            // whether this install holds it (an install holds only the pills its config uses)
            function add(name, row, place) { root.close(); Installs.addPill(name, row, place) }      // the terminal gets the keyboard
            // every bar a pill can go on: the main rows, edges and side bars, monitors with rows of their
            // own, modes with a bar (as commands/install.py --places, configtext.places)
            readonly property var places: {
                Config.revision;
                const rows = ["left", "center", "right"], sideRows = ["top", "middle", "bottom"], out = [];
                const barsOf = (node, monitor, mode) => {
                    node = node && typeof node === "object" ? node : {};
                    const has = k => k in node;
                    if (rows.some(has) || !["top", "bottom", "side"].some(has)) out.push({ bar: "main", monitor: monitor, mode: mode, rows: rows });
                    for (const e of ["top", "bottom"]) if (node[e] && typeof node[e] === "object") out.push({ bar: e, monitor: monitor, mode: mode, rows: rows });
                    for (const s of ["left", "right"]) if (node.side?.[s] && typeof node.side[s] === "object") out.push({ bar: "side-" + s, monitor: monitor, mode: mode, rows: sideRows });
                };
                barsOf(Config.data.bar, "", "");
                for (const [name, own] of Object.entries(Config.data.monitors ?? {}))
                    if (own && typeof own === "object" && [...rows, "top", "bottom", "side"].some(k => k in own)) barsOf(own, name, "");
                for (const [name, m] of Object.entries(Config.data.modes ?? {}))
                    if (m && typeof m === "object" && m.bar !== false) barsOf(m.bar, "", name);
                return out;
            }
            function placeLabel(p) {
                const bar = { main: Language.t("settings.the_bar"), top: Language.t("settings.the_top_bar"), bottom: Language.t("settings.the_bottom_bar"),
                              "side-left": Language.t("settings.the_left_side_bar"), "side-right": Language.t("settings.the_right_side_bar") }[p.bar];
                // a monitor's or a mode's own rows: its name alone; an edge or side bar of it: both
                return [p.bar !== "main" || !(p.monitor || p.mode) ? bar : "", p.monitor, p.mode ? Language.t("settings.mode", { mode: p.mode }) : ""]
                    .filter(x => x).join(" · ");
            }
            function rowLabel(r) {
                return { left: Language.t("settings.left_2"), center: Language.t("settings.centre"), right: Language.t("settings.right_2"), top: Language.t("settings.top_2"), middle: Language.t("settings.middle"), bottom: Language.t("settings.bottom_2") }[r];
            }
            readonly property var others: {
                Config.revision;
                const on = new Set(Config.pillsOnBar().map(p => p.type).concat(Config.services.map(p => p.type)));
                const cat = Pillset.catalog;
                return Object.keys(cat).filter(n => !on.has(n) && !cat[n].core && !cat[n].template)
                    .map(n => ({ name: n, info: cat[n], here: Pillset.present.includes(n) }));
            }
            Gap { visible: pp.others.length > 0 }
            Text {
                visible: pp.others.length > 0
                x: Theme.px(8); height: Theme.px(26); verticalAlignment: Text.AlignVCenter
                text: Language.t("settings.more_pills")
                color: Theme.accent
                font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
            }
            Note { visible: pp.others.length > 0; text: Language.t("settings.not_on_the_bar_put_a") }
            Gap { visible: pp.others.length > 0 }
            Repeater {
                model: pp.others
                delegate: Item {
                    id: orow
                    required property var modelData
                    readonly property string needs: (modelData.info.dependencies ?? []).join(", ")
                    readonly property string state: modelData.here ? Language.t("settings.downloaded") : Language.t("settings.not_downloaded")
                    property bool choosing: false   // Add pressed: which bar, then which row?
                    property var place: null        // the bar chosen (one of pp.places)
                    readonly property var places: pp.places     // (pp isn't seen from the chips' delegates)
                    function placeLabel(p) { return pp.placeLabel(p) }
                    function rowLabel(r) { return pp.rowLabel(r) }
                    function start() { place = places.length === 1 ? places[0] : null; choosing = true }
                    function cancel() { choosing = false; place = null }
                    function add(row) { const p = place; cancel(); pp.add(modelData.name, row, p) }
                    width: pp.width; height: ocol.implicitHeight + Theme.px(10)
                    readonly property bool navStop: true
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.ListItem
                    // its name and description in the bar's language (catalog.json "words", from the pill's languages/)
                    readonly property string shownName: modelData.info.words?.[Language.lang]?.name || modelData.info.words?.en?.name || modelData.name
                    readonly property string shownDescription: modelData.info.words?.[Language.lang]?.description || modelData.info.words?.en?.description || modelData.info.description
                    Accessible.name: shownName + ", " + state
                    Accessible.description: shownDescription + (needs ? ". " + Language.t("settings.needs", { needs: needs }) : "")
                    Accessible.ignored: !visible
                    Column {
                        id: ocol
                        x: Theme.px(8); width: parent.width - Theme.px(16); y: Theme.px(5)
                        spacing: Theme.space(0.25)
                        Item {
                            width: parent.width; height: oname.implicitHeight
                            Text {
                                id: oname
                                text: orow.shownName
                                color: Theme.text
                                font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: true
                            }
                            Text {   // a sign and a word, not colour alone
                                anchors.right: parent.right; anchors.verticalCenter: oname.verticalCenter
                                text: (orow.modelData.here ? "✓ " : "↓ ") + orow.state
                                color: orow.modelData.here ? Theme.accent : Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                        }
                        Text {
                            width: parent.width; wrapMode: Text.WordWrap
                            text: orow.shownDescription
                            color: Theme.textSoft
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        Text {   // what it gives without being on the bar
                            visible: !!orow.modelData.info.service?.gives
                            width: parent.width; wrapMode: Text.WordWrap
                            text: Language.t("settings.background_services_2", { service: Language.pillConfig(orow.modelData.name, "gives", orow.modelData.info.service?.gives) })
                            color: Theme.textSoft
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        Text {
                            visible: orow.needs !== ""
                            width: parent.width; wrapMode: Text.WordWrap
                            text: Language.t("settings.needs", { needs: orow.needs })
                            color: Theme.textFaint
                            font.family: Theme.font; font.pixelSize: Theme.fs("small")
                        }
                        // Add, then where: a terminal fetches it (if this install doesn't hold it), puts
                        // it at the end of that row, installs its packages when you say so
                        Item { width: 1; height: Theme.px(4) }
                        Flow {
                            width: parent.width
                            spacing: Theme.space(1.5)
                            Chip { toggles: false
                                visible: !orow.choosing
                                text: Language.t("settings.add")
                                accessibleName: Language.t("settings.add_2", { name: orow.shownName })
                                onClicked: orow.start()
                            }
                            // or only what it gives the bar (config.json "services"): a terminal, as for Add
                            Chip { toggles: false
                                visible: !orow.choosing && !!orow.modelData.info.service?.gives
                                text: Language.t("settings.add_only_background_services")
                                accessibleName: Language.t("settings.add_only_the_background_services_of", { type: orow.shownName })
                                onClicked: { root.close(); Installs.addService(orow.modelData.name) }
                            }
                            // more than one bar (edges, side bars, monitors, modes): which one first
                            Label { visible: orow.choosing && !orow.place; height: Theme.px(26); verticalAlignment: Text.AlignVCenter; text: Language.t("settings.which_bar") }
                            Repeater {
                                model: orow.choosing && !orow.place ? orow.places : []
                                delegate: Chip { toggles: false
                                    required property var modelData
                                    text: orow.placeLabel(modelData)
                                    accessibleName: Language.t("settings.add_3", { name: orow.shownName, place_label: orow.placeLabel(modelData) })
                                    onClicked: orow.place = modelData
                                }
                            }
                            Label {
                                visible: !!orow.place; height: Theme.px(26); verticalAlignment: Text.AlignVCenter
                                text: orow.places.length > 1 && orow.place ? orow.placeLabel(orow.place) + " · " + Language.t("settings.which_row") : Language.t("settings.where_on_the_bar")
                            }
                            Repeater {
                                model: orow.place ? orow.place.rows : []
                                delegate: Chip { toggles: false
                                    required property string modelData
                                    text: orow.rowLabel(modelData)
                                    accessibleName: Language.t("settings.add_3", { name: orow.shownName, place_label: (orow.places.length > 1 ? orow.placeLabel(orow.place) + ", " : "") + orow.rowLabel(modelData) })
                                    onClicked: orow.add(modelData)
                                }
                            }
                            Chip { toggles: false
                                visible: orow.choosing
                                text: Language.t("settings.cancel")
                                onClicked: orow.cancel()
                            }
                        }
                    }
                }
            }
        }
    }

    // Apps in the theme: the installed apps that can take the bar's colours, each on or off
    Component {
        id: appsPage
        CardList {
            spacing: 0
            id: ap
            width: parent ? parent.width : 0
            Component.onCompleted: root.readApps()
            Note { text: Language.t("settings.they_take_the_bar_s_colours") }
            Gap {}
            Repeater {
                model: root.appList
                delegate: Column {
                    id: arow
                    required property var modelData
                    readonly property bool asking: root.askApp === modelData.app
                    width: ap.width
                    Item {
                        width: ap.width; height: Theme.px(32)
                        Text {
                            x: Theme.px(8); width: Theme.px(260); anchors.verticalCenter: parent.verticalCenter
                            elide: Text.ElideRight
                            text: root.appTitle(arow.modelData)
                            color: arow.modelData.on ? Theme.text : Theme.textSoft
                            font.family: Theme.font; font.pixelSize: Theme.fs("body")
                        }
                        OnOff {
                            x: Theme.px(280); anchors.verticalCenter: parent.verticalCenter
                            name: root.appTitle(arow.modelData)
                            on: arow.modelData.on || arow.asking
                            onTurned: v => root.setApp(arow.modelData, v)
                        }
                    }
                    // not set up yet: what the installer will do, and Set up / Cancel (nothing runs before)
                    CardList {
                        visible: arow.asking
                        width: ap.width
                        spacing: Theme.space(1); bottomPadding: Theme.space(2)
                        Note {
                            text: arow.modelData.app === "sddm" ? Language.t("settings.login_screen_needs_sudo")
                                : Language.t("settings.app_needs_a_line", { app: root.appTitle(arow.modelData), file: arow.modelData.file || "?" })
                        }
                        CardRow {
                            x: Theme.px(8); spacing: Theme.space(1.5)
                            Chip { toggles: false; text: Language.t("settings.set_up"); accent: Theme.accent; onClicked: root.setApp(arow.modelData, "setup") }
                            Chip { toggles: false; text: Language.t("settings.cancel"); onClicked: root.askApp = "" }
                        }
                    }
                }
            }
            Gap {}
            Note { text: Language.t("settings.which_file_each_one_gets_docs") }
        }
    }

    // Accessibility: which aids are set up (the installer's), and a terminal to choose and set them up
    Component {
        id: accessPage
        CardList {
            spacing: 0
            id: acp
            width: parent ? parent.width : 0
            Component.onCompleted: root.readAccess()
            Note { text: Language.t("settings.what_the_installer_sets_up_for") }
            Note { text: Language.t("settings.a_screen_reader_reads_that_terminal") }
            Gap {}
            Repeater {
                model: root.accessNeeds
                delegate: Item {
                    id: arow
                    required property var modelData
                    readonly property bool on: root.accessOn.includes(modelData.key)
                    width: acp.width; height: Math.max(Theme.px(30), label.implicitHeight + Theme.px(10))
                    readonly property bool navStop: true
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.ListItem
                    Accessible.name: Language.t(modelData.label) + ", " + (on ? Language.t("settings.set_up_2") : Language.t("settings.not_set_up"))
                    Accessible.ignored: !visible
                    Text {
                        id: label
                        x: Theme.px(8); width: parent.width - Theme.px(150); anchors.verticalCenter: parent.verticalCenter
                        wrapMode: Text.WordWrap
                        text: Language.t(arow.modelData.label)
                        color: arow.on ? Theme.text : Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.fs("body")
                    }
                    Text {   // a sign and a word, not colour alone
                        anchors.right: parent.right; anchors.rightMargin: Theme.px(8); anchors.verticalCenter: parent.verticalCenter
                        text: arow.on ? "✓ " + Language.t("settings.set_up_2") : "– " + Language.t("settings.not_set_up")
                        color: arow.on ? Theme.accent : Theme.textFaint
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }
            Gap {}
            Item {
                width: acp.width; height: Theme.px(28)
                Chip { toggles: false
                    x: Theme.px(8)
                    text: Language.t("settings.choose_and_set_up")
                    onClicked: { root.close(); Installs.setUpAccess() }     // the terminal gets the keyboard
                }
            }
            Gap {}
            Note { text: Language.t("settings.taking_one_out_again_install_sh") }
        }
    }

    // Keyboard shortcuts: your keys file (keys.json, elements/KeyMap.qml), each action with its keys: a key
    // taken off with Enter on it, one added by pressing it (KeyMap.listen); then Hyprland's other binds
    // (elements/scripts/keybinds.py: its list, with what hyprland.lua says each does; read again after each
    // Hyprland reload, so an edit shows), as they are
    // the bar's own calls, said in words (else what the bind runs, as it is)
    function bindLabel(b) {
        const d = String(b.does ?? "");
        const known = {
            "bar nav": Language.t("settings.the_keyboard_to_the_bar"),
            "launcher toggle": Language.t("settings.open_the_launcher"),
            "music toggle": Language.t("settings.the_music_card"),
            "music next": Language.t("settings.next_track"),
            "music previous": Language.t("settings.previous_track"),
            "music playPause": Language.t("settings.play_pause"),
            "shot area": Language.t("settings.screenshot") + ": " + Language.t("settings.area"),
            "shot window": Language.t("settings.screenshot") + ": " + Language.t("settings.window"),
            "shot screen": Language.t("settings.screenshot") + ": " + Language.t("settings.screen"),
            "record": Language.t("settings.start_or_stop_a_recording"),
            "notifs toggle": Language.t("settings.notifications"),
            "settings toggle": Language.t("settings.all_settings")
        };
        if (b.bar && known[d]) return known[d];
        // a run of digit keys (keybinds.py digit_runs: Super+1…0), as one line: the workspaces they reach
        if (b.digits?.length) {
            const range = b.digits[0] + "–" + b.digits[b.digits.length - 1];
            if (d === "focus") return Language.t("settings.to_workspace", { range: range });
            if (d === "move") return Language.t("settings.move_the_window_to_workspace", { range: range });
            return d + " " + range;
        }
        const mode = /^mode toggle (\S+)/.exec(d);
        if (b.bar && mode) return Language.t("settings.mode", { mode: mode[1] });
        return d;
    }
    component KeyRow: Item {        // a shortcut: its keys, and what it does
        id: kr
        property string keys
        property string text
        property string note: ""
        readonly property bool navStop: true
        readonly property bool a11ySpeaks: true
        Accessible.role: Accessible.StaticText
        Accessible.name: keys + ": " + text + (note ? ". " + note : "")
        x: Theme.px(8); width: parent ? parent.width - Theme.px(16) : 0
        height: Math.max(keyText.height, what.height) + Theme.space(1)
        Text {
            id: keyText
            width: Theme.px(150)
            text: kr.keys
            wrapMode: Text.Wrap
            color: Theme.accent
            font.family: Theme.font; font.pixelSize: Theme.fs("small"); font.bold: true
        }
        Text {
            id: what
            x: keyText.width + Theme.space(2); width: kr.width - x
            text: kr.text + (kr.note ? "  ·  " + kr.note : "")
            wrapMode: Text.Wrap
            color: Theme.text
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    // ⚙ waiting for a key to bind: "part/action" while it is
    property string keyWaiting: ""
    function listenFor(part, action) {
        const name = KeyMap.label(action);
        keyWaiting = part + "/" + action;
        root.focusCard();                   // (off the + chip: Enter and Space are keys to bind too)
        root.Accessible.announce(Language.t("settings.press_the_new_key", { action: name }), Accessible.Assertive);
        KeyMap.listen(k => {
            root.keyWaiting = "";
            if (!k) return;                 // Esc: given up
            const now = KeyMap.keysOf(part, action);
            if (!now.includes(k)) KeyMap.setKeys(part, action, now.concat([k]));
            root.Accessible.announce(Language.t("settings.key_added", { key: k, action: name }), Accessible.Assertive);
        });
    }
    Component {
        id: keysPage
        CardList {
            id: kp
            spacing: 0
            width: parent ? parent.width : 0
            property var binds: []
            Process {
                id: readBinds
                running: true
                command: ["python3", Quickshell.shellPath("elements/scripts/keybinds.py")]
                stdout: StdioCollector { onStreamFinished: { try { kp.binds = JSON.parse(text) } catch (e) { kp.binds = [] } } }
            }
            // an edit to hyprland.lua, or the bar's binds written again: Hyprland reloads, and so does this list
            Connections { target: Compositor; function onReloaded() { readBinds.running = true } }
            // keys.json's parts: the Hyprland binds, the bar's navigation, then each card's
            readonly property var parts: { KeyMap.data; const ps = Object.keys(KeyMap.data);
                return ["hyprland", "bar"].filter(p => ps.includes(p)).concat(ps.filter(p => p !== "hyprland" && p !== "bar")) }
            Note { text: Language.t("settings.keys_intro") }
            Repeater {
                model: kp.parts
                Column {
                    id: kpart
                    required property string modelData
                    width: kp.width
                    Gap {}
                    Label {
                        leftPadding: Theme.space(2); height: Theme.px(22)
                        text: kpart.modelData === "hyprland" ? Language.t("settings.anywhere_on_the_desktop")
                            : kpart.modelData === "bar" ? Language.t("settings.in_the_bar_while_the_keyboard")
                            : Language.t("settings.a_card_s_keys", { pill: Language.pillName(kpart.modelData) })
                    }
                    Repeater {
                        model: { KeyMap.data; return Object.keys(KeyMap.data[kpart.modelData] ?? {}) }
                        KeyEdit { required property string modelData; settings: root; keyPart: kpart.modelData; keyAction: modelData }
                    }
                }
            }
            Gap {}
            Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.hyprland_s_other_keys") }
            Repeater {      // (not the bar's own file's: they're above)
                model: kp.binds.filter(b => !b.action)
                KeyRow { required property var modelData; keys: modelData.keys.join("+"); text: root.bindLabel(modelData); note: modelData.description }
            }
        }
    }

    // Captures: what screenshots, recordings and screen sharing leave out (elements/CaptureChoices.qml)
    Component {
        id: capturesPage
        CardList {
            id: cpp
            spacing: 0
            width: parent ? parent.width : 0
            Note { text: Language.t("settings.what_screenshots_recordings_and_screen_sharing") }
            Gap {}
            // one setting a row, on or off (the capture card has them as chips)
            FormRow {
                label: Language.t("bar.no_bar_in_captures")
                OnOff { name: Language.t("bar.no_bar_in_captures"); on: !Captures.bar; onTurned: v => Captures.setNoBar(v) }
            }
            FormRow {
                label: Language.t("bar.no_notifications_in_captures")
                OnOff { name: Language.t("bar.no_notifications_in_captures"); on: !Config.captureNotifications; onTurned: v => Captures.setNoNotifications(v) }
            }
            CaptureChoices { x: Theme.px(6); width: cpp.width - Theme.px(12); chips: false }
            Gap {}
            Note { text: Language.t("settings.a_count_in_before_a_screen") }
            FormRow {      // (the capture card has the same as chips: CountInChips)
                label: Language.t("settings.count_in")
                DropDown {
                    host: root; label: Language.t("settings.count_in"); navId: "captures-countin"
                    options: [0, 3, 5, 10].concat([0, 3, 5, 10].includes(Captures.countIn) ? [] : [Captures.countIn])
                        .map(n => [n, n ? Language.t("bar.s", { model_data: n }) : Language.t("bar.no_count_in")])
                    value: Captures.countIn
                    onChosen: v => Captures.setCountIn(v)
                }
            }
        }
    }

    // Automations: things by themselves, by the clock, the sun, the days and the weather (a form: only
    // what applies, one setting a row: docs/explanation/decisions.md)
    // (Automations.qml); the whole list is written into config.json's "automations" at each change,
    // one per line
    Component {
        id: automationsPage
        CardList {
            id: rp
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
                            Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.when"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                            DropDown {
                                host: root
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
                            host: root; onEscaped: root.focusCard()
                            label: Language.t("settings.starts"); spec: card.r.from ?? ""; fallback: "18:00"; navId: card.index + "-from"
                            onPicked: v => rp.change(card.index, "from", v)
                        }
                        TimePick {
                            visible: whenRow.mode !== "all"
                            fixed: whenRow.mode !== "mixed"
                            host: root; onEscaped: root.focusCard()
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
                                Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.repeats"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                                DropDown {
                                    host: root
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
                                Item { width: root.autoLabelWidth; height: Theme.px(22) }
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
                                Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.cap(Language.t("settings.interval")); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                                Field {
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
                                    Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: dateRow.word; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                                    Field {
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
                            Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.weather"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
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
                                    Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: bound.index === 0 ? Language.t("settings.temperature") : ""; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                                    Text { height: Theme.px(24); verticalAlignment: Text.AlignVCenter; text: bound.word; color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                                    DropDown {
                                        host: root
                                        label: Language.t("settings.choice_in", { label: Language.t("settings.temperature"), choice: bound.word })
                                        navId: card.index + "-temp-" + bound.modelData
                                        options: [[false, "+"], [true, "−"]]
                                        value: bound.minus
                                        onChosen: v => { bound.minus = v; if (bound.n) tempRow.put(bound.modelData, (v ? -1 : 1) * Math.abs(bound.n)) }
                                    }
                                    Field {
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
                            Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.app"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                            Field {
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
                                    width: root.autoLabelWidth; height: Theme.control
                                    Chip {
                                        text: Language.t("settings.theme"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                        selected: themeRows.on; accent: Theme.accent
                                        onClicked: rp.setLook(card.index, selected ? null : "dark", null)
                                    }
                                }
                                DropDown {
                                    visible: themeRows.on
                                    host: root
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
                                Text { height: Theme.px(24); width: root.autoLabelWidth; verticalAlignment: Text.AlignVCenter; text: Language.t("settings.variant"); color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small") }
                                DropDown {
                                    host: root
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
                                width: root.autoLabelWidth; height: Theme.control
                                Chip {
                                    text: Language.cap(Language.t("settings.night_light")); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                    selected: !!card.r.nightLight; accent: Theme.accent
                                    onClicked: rp.change(card.index, "nightLight", selected ? null : 3500)
                                }
                            }
                            Field {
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
                                width: root.autoLabelWidth; height: Theme.control
                                Chip {
                                    text: Language.t("settings.wallpaper"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                    selected: wallRow.on || !!card.r.wallpaper; accent: Theme.accent
                                    onClicked: { if (selected) { wallRow.on = false; rp.change(card.index, "wallpaper", null) } else wallRow.on = true }
                                }
                            }
                            Field {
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
                                width: root.autoLabelWidth; height: Theme.control
                                Chip {
                                    text: Language.t("settings.bar_mode"); implicitHeight: Theme.control; pixelSize: Theme.fs("small"); padding: Theme.space(1.5)
                                    selected: !!card.r.mode; accent: Theme.accent
                                    onClicked: rp.change(card.index, "mode", selected ? null : (Object.keys(Modes.modes)[0] ?? null))
                                }
                            }
                            DropDown {
                                visible: !!card.r.mode
                                host: root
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
                                    width: root.autoLabelWidth; height: Theme.control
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
                                Field {
                                    visible: launchRows.shown
                                    value: card.r.launch ?? ""; placeholder: Language.t("settings.launch_a_command"); width: Theme.px(300)
                                    accessibleName: Language.t("settings.launch")
                                    onPicked: t => rp.change(card.index, "launch", t.trim() === "" ? null : t)
                                }
                            }
                            CardFlow {
                                visible: launchRows.shown
                                width: parent.width; spacing: Theme.space(1)
                                Item { width: root.autoLabelWidth; height: Theme.control }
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
                    Field {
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
    }

    // Theme in All settings: the themes (the card's page), then the wallpaper and the pointer of the
    // theme on now: yours (config.json) over the theme's own (its file's "wallpaper", "cursor"), and
    // "Restore default" while yours is there. Each only while it follows the theme (themeApps).
    Component {
        id: themeFullPage
        CardList {
            id: tf
            width: parent ? parent.width : 0
            spacing: 0
            Loader { width: parent.width; sourceComponent: themePage }
            Gap {}

            // ── the wallpaper: an automation's, yours (config.json "wallpaper" "pictures"), the theme's, a gradient ──
            readonly property bool wallOn: Config.themeApps.wallpaper !== false
            readonly property var pics: Config.wallpaper.pictures && typeof Config.wallpaper.pictures === "object" ? Config.wallpaper.pictures : ({})
            readonly property string scheme: Theme.name.split("/")[0]
            // yours that this theme takes, the most exact first (as theming/apply.py picks): its key, or ""
            readonly property string ownKey: [Theme.name, scheme, Theme.light ? "light" : "dark", "default"]
                .find(k => typeof pics[k] === "string" && pics[k] !== "") ?? ""
            readonly property var themeWall: Theme.theme.wallpaper ?? null
            function setPic(path) {
                const p = JSON.parse(JSON.stringify(pics));
                if (path) p[ownKey || Theme.name] = path; else delete p[ownKey];
                Config.setMembers("wallpaper", { pictures: Object.keys(p).length ? p : null });
            }
            function wallSource() {
                if (Theme.automationWallpaper) return Language.t("settings.wall_from_automation", { path: Theme.automationWallpaper });
                if (ownKey) return Language.t({ default: "settings.wall_yours_every", light: "settings.wall_yours_light", dark: "settings.wall_yours_dark" }[ownKey]
                                              ?? (ownKey === scheme ? "settings.wall_yours_scheme" : "settings.wall_yours_theme"),
                                              { path: pics[ownKey], scheme: Theme.theme.name ?? scheme });
                // the theme's only once it's there (not downloaded yet, or offline: the gradient shows)
                if (themeWall?.url && wallShown.startsWith(themePictures)) return Language.t("settings.wall_the_theme_s", { credit: themeWall.credit ?? "", licence: themeWall.licence ?? "" });
                return Language.t("settings.wall_gradient");
            }
            // the one shown now (theming/apply.py's link) and where it points: read again after each run of it
            readonly property string wallLink: Paths.state + "/theme/wallpaper"
            readonly property string themePictures: Paths.data + "/wallpapers/"
            property string wallShown: ""
            Process {
                id: wallRead
                running: tf.wallOn
                command: ["readlink", "-f", tf.wallLink]
                stdout: StdioCollector { onStreamFinished: tf.wallShown = text.trim() }
            }
            readonly property int applied: Theme.applied
            onAppliedChanged: {
                wallImage.source = ""; wallImage.source = Qt.binding(() => tf.wallOn ? "file://" + tf.wallLink : "");
                if (wallOn) wallRead.running = true      // (it's done by then: a quick one)
            }

            FormRow {
                label: Language.t("settings.wallpaper")
                Note {
                    visible: !tf.wallOn
                    x: 0; width: parent.width
                    text: Language.t("settings.the_wallpaper_doesn_t_follow_the")
                }
                Rectangle {     // what it looks like now
                    visible: tf.wallOn
                    width: Theme.px(120); height: Theme.px(68); radius: Theme.px(6)
                    color: Theme.bgRaised; clip: true
                    Image {
                        id: wallImage
                        anchors.fill: parent
                        source: tf.wallOn ? "file://" + tf.wallLink : ""
                        sourceSize.width: Theme.px(240)
                        asynchronous: true; cache: false
                        fillMode: Image.PreserveAspectCrop
                    }
                }
                Column {
                    visible: tf.wallOn
                    width: Math.max(Theme.px(160), parent.width - Theme.px(120) - Theme.space(1.5))
                    spacing: Theme.space(1)
                    Note { x: 0; width: parent.width; text: tf.wallSource() }
                    Field {
                        width: parent.width
                        value: tf.ownKey ? tf.pics[tf.ownKey] : ""
                        placeholder: Language.t("settings.a_picture_or_a_folder_of")
                        accessibleName: Language.t("settings.wallpaper")
                        onPicked: t => tf.setPic(t.trim())
                    }
                    Chip {
                        visible: tf.ownKey !== ""
                        toggles: false      // an action: a screen reader doesn't say on/off
                        text: Language.t("settings.restore_default")
                        accessibleName: Language.t("settings.wallpaper") + ": " + text
                        onClicked: tf.setPic("")
                    }
                }
            }

            // ── the pointer: yours (config.json "cursorTheme", "cursorColor", "cursorOutline") over the theme's ──
            readonly property bool cursorOn: Config.themeApps.cursor === true
            readonly property string ownCursor: Config.data.cursorTheme || ""
            readonly property bool ownColours: !!(Config.data.cursorColor || Config.data.cursorOutline)
            property var cursorThemes: []       // the installed ones (theming/apply.py cursors)
            Process {
                running: tf.cursorOn
                command: ["python3", "-I", Quickshell.shellPath("theming/apply.py"), "cursors"]
                stdout: StdioCollector { onStreamFinished: { try { tf.cursorThemes = JSON.parse(text) } catch (e) { tf.cursorThemes = [] } } }
            }
            FormRow {
                label: Language.t("settings.pointer")
                Note {
                    visible: !tf.cursorOn
                    x: 0; width: parent.width
                    text: Language.t("settings.the_pointer_doesn_t_follow_the")
                }
                DropDown {
                    visible: tf.cursorOn
                    host: root; label: Language.t("settings.pointer"); navId: "pointer"
                    options: [["", Language.t("settings.pointer_the_theme_s")]]
                        .concat(tf.cursorThemes.map(n => [n, n]))
                        .concat(tf.ownCursor && !tf.cursorThemes.includes(tf.ownCursor) ? [[tf.ownCursor, Language.t("settings.pointer_not_installed", { name: tf.ownCursor })]] : [])
                    value: tf.ownCursor
                    onChosen: v => Config.setValue("cursorTheme", v || null)
                }
                Text {      // your colours for the theme's pointer
                    visible: tf.cursorOn && !tf.ownCursor && tf.ownColours
                    height: Theme.control; verticalAlignment: Text.AlignVCenter
                    text: Language.t("settings.pointer_your_colours", { color: Config.data.cursorColor || "accent", outline: Config.data.cursorOutline || "text" })
                    color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                Chip {
                    visible: tf.cursorOn && (tf.ownCursor !== "" || tf.ownColours)
                    toggles: false      // an action: a screen reader doesn't say on/off
                    text: Language.t("settings.restore_default")
                    accessibleName: Language.t("settings.pointer") + ": " + text
                    onClicked: { Config.setValue("cursorTheme", null); Config.setValue("cursorColor", null); Config.setValue("cursorOutline", null) }
                }
            }

            FormRow {   // config.json "contrast": the theme's own colours, or every text colour readable (WCAG AA)
                label: Language.t("settings.contrast")
                DropDown {
                    host: root; label: Language.t("settings.contrast"); navId: "theme-contrast"
                    options: [[false, Language.cap(Language.t("settings.the_theme_s"))], [true, Language.cap(Language.t("settings.readable_wcag_aa"))]]
                    value: Theme.readable === true
                    onChosen: v => Config.setValue("contrast", v ? "readable" : null)
                }
            }
            Item { width: Theme.px(1); height: Theme.px(14) }
            Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.fonts") }
            CardList {
                spacing: 0
                id: fontsBlock
                width: parent.width
                Repeater {
                    model: root.fontRows
                    delegate: Column {
                        id: frow
                        required property var modelData
                        readonly property string key: modelData.key
                        readonly property string own: Theme.ownFont(key)          // config.json's, "" = the theme's
                        readonly property string shown: own || modelData.theme
                        readonly property bool picking: root.fontPicking === key
                        width: parent.width
                        Item {
                            width: parent.width; height: root.rowHeight
                            readonly property real labelWant: fname.implicitWidth + Theme.px(4)
                            Text {
                                id: fname
                                x: Theme.px(8); width: root.formLabelWidth; anchors.verticalCenter: parent.verticalCenter
                                elide: Text.ElideRight
                                text: Language.t(frow.modelData.label)
                                color: frow.own ? Theme.text : Theme.textSoft
                                font.family: Theme.font; font.pixelSize: Theme.fs("small")
                            }
                            Rectangle {   // the font in use, in itself: a click opens the list
                                id: fontButton
                                x: Theme.px(12) + root.formLabelWidth; width: parent.width - x - Theme.px(28); height: Theme.px(22); radius: Theme.px(6)
                                anchors.verticalCenter: parent.verticalCenter
                                color: fbm.containsMouse || frow.picking ? Theme.bgHigh : Theme.bgRaised
                                Text {
                                    anchors.left: parent.left; anchors.leftMargin: Theme.space(2)
                                    anchors.right: themesLabel.visible ? themesLabel.left : parent.right; anchors.rightMargin: Theme.space(2)
                                    anchors.verticalCenter: parent.verticalCenter
                                    elide: Text.ElideRight
                                    text: frow.shown
                                    color: Theme.text
                                    font.family: frow.shown; font.pixelSize: Theme.fs("body")
                                }
                                Text {
                                    id: themesLabel
                                    visible: !frow.own
                                    anchors.right: parent.right; anchors.rightMargin: Theme.space(2)
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: Language.t("settings.the_theme_s")
                                    color: Theme.textFaint
                                    font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                                }
                                MouseArea {
                                    id: fbm
                                    anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                    onClicked: {
                                        root.pinForInput();
                                        root.fontPicking = frow.picking ? "" : frow.key;
                                        if (root.fontPicking) { search.text = ""; search.forceActiveFocus() }
                                    }
                                }
                            }
                            Text {   // back to the theme's font
                                anchors.right: parent.right; anchors.rightMargin: Theme.space(1.5)
                                anchors.verticalCenter: parent.verticalCenter
                                visible: frow.own !== ""
                                text: "↺"
                                color: frm.containsMouse ? Theme.accent : Theme.textDim
                                font.family: Theme.font; font.pixelSize: Theme.fs("medium")
                                MouseArea { id: frm; anchors.fill: parent; anchors.margins: -Theme.space(1); hoverEnabled: true
            readonly property bool a11ySpeaks: true; Accessible.role: Accessible.Button; Accessible.name: Language.t("settings.reset"); Accessible.ignored: !visible
                                            cursorShape: Qt.PointingHandCursor; onClicked: root.setFont(frow.key, "") }
                            }
                        }
                        Item {   // the list: type to narrow it, ↑/↓ and Enter or a click to choose, Esc closes
                            id: picker
                            visible: frow.picking
                            width: parent.width; height: visible ? Theme.px(26) + list.height + (note.visible ? note.height + Theme.px(4) : 0) + Theme.px(6) : 0
                            readonly property var matches: {
                                const q = search.text.trim().toLowerCase();
                                const all = frow.key === "monospace" ? root.monoFamilies : frow.key === "bar" ? root.iconFamilies : root.families;
                                return q ? all.filter(f => f.toLowerCase().includes(q)) : all;
                            }
                            Rectangle {
                                x: Theme.px(12) + root.formLabelWidth; width: parent.width - x - Theme.px(28); height: Theme.px(22); radius: Theme.px(6)
                                color: Theme.bgRaised
                                border.width: Theme.px(1); border.color: search.activeFocus ? Theme.accent : "transparent"
                                TextInput {
                                    id: search
                                    Accessible.name: Language.t("settings.search_fonts", { count: picker.matches.length })
                                    Accessible.ignored: !visible
                                    anchors.fill: parent; anchors.leftMargin: Theme.space(2); anchors.rightMargin: Theme.space(2)
                                    verticalAlignment: TextInput.AlignVCenter
                                    color: Theme.text; selectionColor: Theme.bgSelect
                                    font.family: Theme.font; font.pixelSize: Theme.fs("small")
                                    Text {
                                        anchors.verticalCenter: parent.verticalCenter
                                        visible: !search.text && !search.preeditText
                                        text: Language.t("settings.search_fonts", { count: picker.matches.length })
                                        color: Theme.textFaint
                                        font: search.font
                                    }
                                    onTextEdited: list.currentIndex = 0
                                    Keys.onDownPressed: list.incrementCurrentIndex()
                                    Keys.onUpPressed: list.decrementCurrentIndex()
                                    Keys.onReturnPressed: { const f = list.model[list.currentIndex]; if (f) root.setFont(frow.key, f) }
                                    Keys.onEnterPressed: { const f = list.model[list.currentIndex]; if (f) root.setFont(frow.key, f) }
                                    Keys.onEscapePressed: { root.fontPicking = ""; root.focusCard() }
                                }
                            }
                            ListView {
                                id: list
                                x: Theme.px(12) + root.formLabelWidth; y: Theme.px(26); width: parent.width - x - Theme.px(28)
                                height: Math.min(8, Math.max(1, count)) * Theme.px(22)
                                clip: true
                                model: parent.matches
                                boundsBehavior: Flickable.StopAtBounds
                                highlightMoveDuration: 0
                                delegate: Rectangle {
                                    required property string modelData
                                    required property int index
                                    width: ListView.view.width; height: Theme.px(22); radius: Theme.px(4)
                                    color: index === list.currentIndex || im.containsMouse ? Theme.bgHigh : "transparent"
                                    Text {
                                        anchors.fill: parent; anchors.leftMargin: Theme.space(2)
                                        verticalAlignment: Text.AlignVCenter
                                        elide: Text.ElideRight
                                        text: modelData
                                        color: modelData === frow.shown ? Theme.accent : Theme.text
                                        font.family: modelData; font.pixelSize: Theme.fs("body")
                                    }
                                    MouseArea { id: im; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor
                                                onClicked: root.setFont(frow.key, modelData) }
                                }
                            }
                            Text {
                                id: note
                                visible: frow.key === "bar"
                                x: Theme.px(12) + root.formLabelWidth; y: list.y + list.height + Theme.px(4); width: parent.width - x - Theme.px(28)
                                wrapMode: Text.WordWrap
                                text: Language.t("settings.only_fonts_with_the_bar_s")
                                color: Theme.textFaint
                                font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                            }
                        }
                    }
                }
            }
        }
    }

    // Your own theme: a whole theme from one colour (ThemeEditor.qml), its own section so it starts at the
    // top, from the theme on now. Leaving the section (or ⚙) keeps what you made as your theme "Current";
    // Done keeps it now, Cancel puts back the theme you had. Both stay here, the editor starting again from
    // the theme on (the section isn't changed under a theme that is changing).
    Component {
        id: editorPage
        CardList {
            id: ep
            width: parent ? parent.width : 0
            spacing: 0
            function again() { edLoader.active = false; Qt.callLater(() => edLoader.active = true) }
            CardRow {
                leftPadding: Theme.space(1.5); bottomPadding: Theme.space(1.5)
                spacing: Theme.space(1)
                Chip {
                    toggles: false      // an action: a screen reader doesn't say on/off
                    text: Language.t("settings.editor_done")
                    onClicked: edLoader.item?.keep()
                }
                Chip {
                    toggles: false
                    text: Language.t("settings.cancel")
                    onClicked: { edLoader.item?.cancel(); ep.again() }
                }
            }
            Loader {
                id: edLoader
                width: parent.width
                // saved by a name: the editor again, on the new theme, once its saving (a Process of its own) is done
                sourceComponent: Component { ThemeEditor { host: root; width: edLoader.width; onDone: Qt.callLater(ep.again) } }
            }
        }
    }

    // All settings: the sections down the left, the one chosen on the right (↑/↓ move between them)
    fullView: Component { Item {
        readonly property Item sectionViewItem: sectionView     // (the pill reaches them: its keys, navBack)
        readonly property Item sectionListItem: sectionList
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        // the keyboard (elements/CardNavigation.js): the sections (one stop, ↑/↓ change it) beside the one open
        readonly property string cardLayout: "columns"

        CardHeading { pill: root; text: Language.t("settings.all_settings") }
        CardHeaderRow {
            pill: root
            Text {
                text: Language.t("settings.section_tab_into_it_pgup_pgdn")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
        }
        Column {
            id: sectionList
            x: Theme.px(8); y: Theme.px(44)
            width: Theme.px(190)
            spacing: Theme.space(0.5)
            Repeater {
                model: root.sections
                delegate: Rectangle {
                    required property var modelData
                    required property int index
                    readonly property bool cur: root.section === modelData.key
                    width: sectionList.width; height: Theme.px(32); radius: Theme.px(8)
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Button
                    Accessible.name: Language.t("settings.section_of", { label: modelData.label, section: index + 1, count: root.sections.length })
                    Accessible.ignored: !visible
                    color: cur ? Theme.bgHigh : sm.containsMouse ? Theme.bgRaised : "transparent"
                    Text {
                        id: sIcon
                        x: Theme.px(12); anchors.verticalCenter: parent.verticalCenter
                        width: Theme.px(18)
                        text: Theme.icon(modelData.icon)
                        color: parent.cur ? Theme.accent : Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.px(14)
                    }
                    Text {
                        x: sIcon.x + sIcon.width + Theme.px(10); anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - x - Theme.px(8); elide: Text.ElideRight
                        text: modelData.label
                        color: parent.cur ? Theme.text : Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.fs("body"); font.bold: parent.cur
                    }
                    RowArea { id: sm
                                onClicked: { root.section = modelData.key; root.takeFocus() }
                                // the bar's keyboard navigation: the list is one stop, on the section you're in
                                readonly property var navGroup: sectionList
                                readonly property bool navGroupHere: parent.cur
                                function navOwnKey(k) {     // ↑/↓: the section before / after
                                    const d = k === Qt.Key_Down ? 1 : k === Qt.Key_Up ? -1 : 0, i = root.sections.indexOf(root.currentSection);
                                    if (!d || i + d < 0 || i + d >= root.sections.length) return false;
                                    root.section = root.sections[i + d].key;
                                    return true;
                                } }
                }
            }
        }
        Rectangle {
            x: sectionList.x + sectionList.width + Theme.px(10); y: Theme.px(44)
            width: Theme.px(1); height: parent.height - y - Theme.px(14)
            color: Theme.border
        }
        Flickable {
            id: sectionView
            // the keyboard's place in the section stays in view
            readonly property Item focused: Window.activeFocusItem
            onFocusedChanged: {
                if (!focused || !root.inSection(focused) || focused === sectionView) return;
                const p = focused.mapToItem(sectionCol, 0, 0);
                if (p.y < contentY + 10) contentY = Math.max(0, p.y - 40);
                else if (p.y + focused.height > contentY + height - 10)
                    contentY = Math.min(Math.max(0, contentHeight - height), p.y + focused.height - height + 40);
            }
            x: sectionList.x + sectionList.width + Theme.px(24); y: Theme.px(40)
            width: parent.width - x - Theme.px(16); height: parent.height - y - Theme.px(10)
            contentHeight: sectionCol.height + 20
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            CardList {
                id: sectionCol
                width: Math.min(Theme.px(620), sectionView.width)
                spacing: 0
                Text {
                    x: Theme.px(8); height: Theme.px(30)
                    text: root.currentSection.label
                    color: Theme.text
                    font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                }
                Loader {
                    id: pageLoader
                    width: parent.width
                    active: root.fullShown
                    sourceComponent: root.currentSection.page
                    // the names' column of the page's rows (FormRow, Utseende's sliders and fonts): as wide
                    // as its widest name, at least 126 px, at most 40 % of the page (wider ones wrap)
                    readonly property real formLabelWidth: Math.round(Math.min(width * 0.4, Math.max(Theme.px(126), root.widestLabel(item))))
                    Binding { target: root; property: "formLabelWidth"; value: pageLoader.formLabelWidth }
                }
            }
        }
        readonly property Item dropLayerItem: fullDropLayer
        Item { id: fullDropLayer; anchors.fill: parent; z: 100 }   // a drop-down's list, over the panel (DropDown.qml)
    } }
}
