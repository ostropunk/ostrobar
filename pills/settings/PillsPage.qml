import QtQuick
import Quickshell
import qs.elements

// Pills: each pill on the bar with settings, each setting with the help its <Name>Config.json
// gives; written into the pill's entry on the bar (Config.setPill), its default taking it out again
CardList {
    id: pp
    property var pill              // SettingsPill
    width: parent ? parent.width : 0
    spacing: Theme.space(1)
    // the pills on the bar that open a card (CardPill: they have a peek), each can open as a card or a panel
    readonly property var cardTypes: {
        PillFiles.revision;
        const out = [];
        for (const b of pill.window?.boxes ?? []) for (const s of b.tabs ?? []) if (s.peek !== undefined && !out.includes(s.objectName)) out.push(s.objectName);
        return out;
    }
    // how a card pill opens: the framework's setting (CardPill.opensAs), offered for each
    readonly property var opensAsOptions: [["", Language.t("settings.as_the_pill_does_it_some"), Language.t("settings.its_own")],
                                           ["card", Language.t("settings.a_card_grown_out_of_its"), Language.t("settings.opens_as_card")],
                                           ["panel", Language.t("settings.a_panel_below_the_bar"), Language.t("settings.opens_as_panel")]]
    // a bar on a side of some screen: every pill on the bar has "text on a side bar" (CardPill.sideText)
    readonly property bool sideBars: { PillFiles.revision; return Quickshell.screens.some(s => Config.edgesFor(s.name).some(e => Config.sides.includes(e))) }
    // [{ type, props, defaults, notes, card, service, onBar }], the pills that have settings (a card pill:
    // opensAs at least; with a side bar, every pill on the bar) or services to keep without them
    // (config.json "services"): the bar's, then the ones kept for their services alone
    readonly property var pills: { PillFiles.revision; const bar = Config.pillsOnBar();
        return bar.concat(Config.services.filter(s => !bar.some(p => p.type === s.type))).map(p => ({
        type: p.type, props: p.props, defaults: PillFiles.settings(p.type), notes: PillFiles.settingNotes(p.type), place: PillFiles.placeable(p.type),
        when: PillFiles.shownWhen(p.type), card: cardTypes.includes(p.type), sideText: PillFiles.sideText(p.type),
        service: PillFiles.service(p.type), onBar: bar.includes(p), extras: PillFiles.extras(p.type)
    })).filter(p => Object.keys(p.defaults).length || p.card || p.service || Object.keys(p.extras).length || (pp.sideBars && p.onBar)) }
    readonly property var byType: { const out = {}; for (const p of pills) out[p.type] = p; return out }
    // a setting applies: no "shownWhen", or the settings it names have one of their values
    function applies(p, key) {
        const cond = p.when[key];
        return !cond || Object.keys(cond).every(o => [].concat(cond[o]).includes(p.props[o] ?? p.defaults[o]));
    }
    Note { text: Language.t("settings.each_pill_s_own_settings_wherever") }
    Gap {}
    Repeater {
        // by name, each block reading its pill: every write makes the list anew, and with the pills
        // themselves as the model it made every block anew too: the keyboard lost its place
        model: ScriptModel { values: pp.pills.map(p => p.type) }
        delegate: Column {
            id: pblock
            required property string modelData
            // (nothing in it for the moment between its pill leaving the list and the block going)
            readonly property var p: pp.byType[modelData] ?? ({ type: modelData, props: {}, defaults: {}, notes: {}, place: {}, when: {}, extras: {} })
            width: pp.width
            spacing: Theme.space(0.5)
            Text {
                x: Theme.px(8); height: Theme.px(26); verticalAlignment: Text.AlignVCenter
                text: Language.pillName(pblock.p.type) + (pblock.p.onBar ? "" : "  ·  " + Language.t("settings.background_services_only_not_on_the"))
                color: Theme.accent
                font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
            }
            // its services kept without it on the bar (config.json "services", elements/Services.qml)
            Column {
                id: svc
                visible: !!pblock.p.service
                width: pblock.width
                readonly property bool kept: Config.isService(pblock.p.type)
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
                               accessibleName: Language.t("settings.add_only_the_background_services_of", { type: Language.pillName(pblock.p.type) })
                               onClicked: Config.setService(pblock.p.type, true) }
                        Chip { text: pblock.p.onBar ? Language.t("settings.only_with_it_on_the_bar") : Language.t("settings.not_kept"); selected: !svc.kept; accent: Theme.accent
                               accessibleName: Language.t("settings.background_services_of", { type: Language.pillName(pblock.p.type), value: text })
                               onClicked: Config.setService(pblock.p.type, false) }
                    }
                }
                Text {
                    x: Theme.px(164); width: svc.width - x - Theme.px(28)
                    wrapMode: Text.WordWrap
                    text: Language.pillConfig(pblock.p.type, "gives", pblock.p.service?.gives) + "\n"
                        + (pblock.p.onBar ? Language.t("settings.kept_they_go_on_working_when")
                                                  : Language.t("settings.not_kept_they_stop_and_the"))
                    color: Theme.textFaint
                    font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    bottomPadding: Theme.space(1)
                }
            }
            // its extras: what it gives other pills, the automations and you; opt-in (config.json "extras")
            Repeater {
                model: ScriptModel { values: Object.keys(pblock.p.extras) }
                delegate: Column {
                    id: xrow
                    required property string modelData
                    readonly property bool on: { PillFiles.revision; return Config.extraOn(xrow.modelData) }
                    readonly property string says: Language.pillConfig(pblock.p.type, "extra." + xrow.modelData, pblock.p.extras[xrow.modelData])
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
                host: pill
                visible: pblock.p.card
                width: pblock.width
                pillType: pblock.p.type
                key: "opensAs"
                label: Language.t("settings.opens_as")
                labelNote: Language.t("settings.how_it_opens_on_hover_and")
                fallback: ""
                own: pblock.p.props.opensAs
                options: pp.opensAsOptions
            }
            PillSetting {   // its text on a side bar, or its glyph alone: every pill's, the user's choice
                host: pill
                visible: pp.sideBars && pblock.p.onBar
                width: pblock.width
                pillType: pblock.p.type
                key: "sideText"
                label: Language.t("settings.text_on_a_side_bar")
                labelNote: Language.t("settings.on_a_side_bar_its_text_too")
                fallback: pblock.p.sideText
                own: pblock.p.props.sideText
            }
            Repeater {
                model: ScriptModel { values: Object.keys(pblock.p.defaults).filter(k => pp.applies(pblock.p, k)) }
                delegate: PillSetting {
                    host: pill
                    required property string modelData
                    width: pblock.width
                    pillType: pblock.p.type
                    key: modelData
                    fallback: pblock.p.defaults[modelData]
                    own: pblock.p.props[modelData]
                    note: pblock.p.notes[modelData]?.note ?? ""
                    options: pblock.p.notes[modelData]?.options ?? []
                    place: pblock.p.place[modelData] ?? null
                    // set settings that stop applying with a new value of this one: [key]
                    unusedWith: v => Object.keys(pblock.p.when).filter(k => {
                        const c = pblock.p.when[k];
                        return c[modelData] !== undefined && pblock.p.props[k] !== undefined && ![].concat(c[modelData]).includes(v);
                    })
                }
            }
            Gap {}
        }
    }
    Note { visible: pp.pills.length === 0; text: Language.t("settings.no_pill_on_the_bar_has") }

    // every other pill the bar has (pills/catalog.json): what it does, what it needs, and
    // whether this install holds it (an install holds only the pills its config uses)
    function add(name, row, place) { pill.close(); Installs.addPill(name, row, place) }      // the terminal gets the keyboard
    // every bar a pill can go on: the main rows, edges and side bars, monitors with rows of their
    // own, modes with a bar (as commands/install.py --places, configtext.places)
    readonly property var places: {
        PillFiles.revision;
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
        PillFiles.revision;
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
                        onClicked: { pill.close(); Installs.addService(orow.modelData.name) }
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
