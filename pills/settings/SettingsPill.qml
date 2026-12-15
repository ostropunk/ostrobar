import QtQuick
import Quickshell
import Quickshell.Io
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
        whenGone(() => {
            if (!reopening) return;     // (⚙ clicked meanwhile: the card)
            allSettings = true;
            pin();
            reopening = false;
        });
    }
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
    onGoneChanged: if (gone) Qt.callLater(backToCard)
    function backToCard() { if (gone && mode === 0 && !reopening) allSettings = false }
    onModeChanged: if (mode === 1) allSettings = false
    onClicked: if (mode === 0) { reopening = false; allSettings = false }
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

    // the drop-down that was picked from (DropDown.qml): the keyboard goes back to it
    // (not `navBack`: that's the Esc function above, which a property of the same name hid: Esc went to the bar)
    property Item navBackItem: null
    property string navBackId: ""
    // a drop-down's list open (DropDown.qml): over the page in dropLayer (the open view's top layer);
    // the keyboard stays in it (navModal, BarNav.qml) and lands on its current choice; Esc closes it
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
    // each in its own file, with this pill as its `pill`; made only while it's shown
    Component { id: themePage; ThemePage { pill: root } }
    Component { id: lookPage; LookPage { pill: root } }
    Component { id: barPage; BarPage { pill: root } }
    Component { id: dateTimePage; DateTimePage { pill: root } }
    Component { id: unitsPage; UnitsPage { pill: root } }
    Component { id: privacyPage; PrivacyPage { pill: root } }
    Component { id: pillsPage; PillsPage { pill: root } }
    Component { id: appsPage; AppsPage { pill: root } }
    Component { id: accessPage; AccessPage { pill: root } }
    Component { id: keysPage; KeysPage { pill: root } }
    Component { id: capturesPage; CapturesPage { pill: root } }
    Component { id: automationsPage; AutomationsPage { pill: root } }
    Component { id: themeFullPage; FullThemePage { pill: root } }
    Component { id: editorPage; EditorPage { pill: root } }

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
