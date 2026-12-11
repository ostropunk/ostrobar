import QtQuick
import QtQuick.Shapes
import QtCore
import QtLocation
import QtPositioning
import Quickshell
import qs.elements
import qs.pills.atlas

// AtlasPill: a map (OpenStreetMap), places searched as you type, routes by car, bike, on foot and by public
// transport, a place sent on (Share: the phone, the browser, other pills) and places from them shown.
//   pill   : a map glyph
//   hover  : a small map of the place chosen (or the bar's place), with the route if there is one, and a
//            search field: typing there opens the map, searching
//   click  : the map in a panel under the bar, over the whole screen with F11 / z or its button (like the mail
//            client): search and the place or the route on the left, the map on the right, its layers
//            (standard, terrain, cycling, public transport, humanitarian) above it. Right click on the
//            map: what's there. Esc closes; / searches.
// A dark theme darkens the map's own tiles (shaders/dark.frag); the route and the marker stay in the theme.
// Backend: Atlas.qml → scripts/atlas.py. Settings: AtlasConfig.json.
CardPill {
    id: root
    accessibleName: Language.t("atlas.map")
    // the keyboard after a result is chosen (the list gone): on the place's name
    property Item placeItem: null
    readonly property var navFocusHint: placeItem

    // ── settings (AtlasConfig.json; config.json "atlas") ──
    property string tiles: "https://tile.openstreetmap.org/"
    property bool darken: true
    property int zoom: 14
    property string locate: "auto"
    property var layers: ["osm", "topo", "cycle", "transit", "hot"]
    property bool themed: true
    property string scheme: "auto"
    Binding { target: Atlas; property: "locateMode"; value: root.locate }
    // light or dark: the choice above the map, else the setting; "auto" as the theme
    readonly property string schemeNow: Atlas.scheme || (["light", "dark"].includes(root.scheme) ? root.scheme : "auto")
    readonly property bool mapLight: schemeNow === "auto" ? Theme.light : schemeNow === "light"
    // the image tiles (the other layers, or no MapLibre) darkened for a dark map: chosen, or as the
    // theme while "darken" is on; the themed one is already in its colours
    readonly property bool darkTiles: !mapLight && !vectorNow && (schemeNow !== "auto" || darken)
    // the layers offered (the setting's, in Atlas.layers' order); one or none: no chips
    readonly property var layerChoice: Atlas.layers.filter(l => (root.layers ?? []).includes(l.id))
    Binding { target: Atlas; property: "layer"; value: "osm"; when: !root.layerChoice.some(l => l.id === Atlas.layer) }

    // hover: a small map of the place (or the bar's place), the route if there is one · click: the map in a
    // panel under the bar, or over the whole screen (F11 / z, or the button: as the mail client)
    peekWidth: Theme.card("S")
    peekHeight: Theme.px(326)
    // the peek's search field takes the keyboard; typing there opens the map, the text in its search
    peekKeyboard: true
    property string typed: ""               // what was typed in the peek, for the card's search to take over
    property bool searchFirst: false        // opened by typing: the keyboard in the card's search
    focusItem: mode === 1 ? (peek?.searchInput ?? null) : searchFirst && full ? full.searchItem.input : null
    fullStyle: "panel"
    panelAlign: besideOther ? "right" : "bar"       // (opened beside a card: at its own edge, that card left in view)
    property bool fullscreen: false
    onFullscreenChanged: if (fullscreen && pinned) root.alone()     // (the cards beside would be under it)
    fullWidth: fullscreen ? (window?.width ?? 2560) - Theme.px(24) : Theme.card(besideOther ? "L" : "XL")
    fullHeight: fullscreen ? (window?.screen?.height ?? 1440) - Theme.barHeight - Theme.panelGap - Theme.panelMargin : Theme.px(640)
    // open: the keyboard in it; closed: no longer opened by typing (typed: the card's search takes it as it's made)
    onModeChanged: { if (mode === 2) root.takeFocus(); else if (mode === 0) searchFirst = false }
    Connections {
        target: Atlas
        // shown from another card (a trip, a place): beside it, which keeps the keyboard; as a card (never fullscreen)
        function onShowRequested() { if (root.here) { root.fullscreen = false; if (!root.pinned) root.openBeside() } }
        function onToggleRequested() { if (root.here) root.pinned = !root.pinned }
    }

    tab: TabRow {
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: Theme.icon("map")
            color: root.tabHovered ? Theme.buttonText : root.mode === 2 ? Theme.accent : Theme.text
            icon: true
        }
    }

    onKeyPressed: e => {
        if (root.mode !== 2) return;
        if (e.key === Qt.Key_Escape) root.pinned = false;
        else if (e.key === Qt.Key_F11 || e.key === Qt.Key_Z) root.fullscreen = !root.fullscreen;
        else if (e.key === Qt.Key_Slash && full) full.searchItem.input.forceActiveFocus();
        else return;
        e.accepted = true;
    }

    // ── the map's tiles: the plugin "osm" with a tile address of its own (the last map type: custom), one
    // per layer, made the first time it's shown (a map's plugin can't change: MapPane makes its map anew).
    // Each layer its own tile cache (one would show another layer's tiles); the standard one Qt's own. ──
    readonly property string cacheRoot: String(StandardPaths.writableLocation(StandardPaths.GenericCacheLocation)).replace(/^file:\/\//, "") + "/QtLocation/5.8/tiles/osm"
    property var plugins: ({})
    function pluginFor(l) {
        if (!plugins[l.id]) plugins[l.id] = tilesComp.createObject(root, {
            host: l.id === "osm" ? root.tiles : l.url,
            cache: l.id === "osm" ? root.cacheRoot : root.cacheRoot + "-" + l.id,
            cacheSize: l.id === "osm" ? 50 * 1024 * 1024 : 20 * 1024 * 1024
        });
        return plugins[l.id];
    }
    // the theme's colours on the map: MapLibre there (a plugin of QtLocation's, the package
    // maplibre-native-qt), the setting on; the style made while the map is seen, again for another theme
    Plugin { id: providers; name: "itemsoverlay" }      // (any plugin: it lists the ones installed)
    readonly property bool hasVector: providers.availableServiceProviders.includes("maplibre")
    function hex(c) { const h = v => ("0" + Math.round(v * 255).toString(16)).slice(-2); return "#" + h(c.r) + h(c.g) + h(c.b) }
    readonly property var roles: ["bg", "text", "textDim", "textSoft", "blue", "green", "yellow", "orange"]
    readonly property var themeColours: ({
        bg: hex(Theme.bgSolid), text: hex(Theme.text), textDim: hex(Theme.textDim), textSoft: hex(Theme.textSoft),
        blue: hex(Theme.blue), green: hex(Theme.green), yellow: hex(Theme.yellow), orange: hex(Theme.orange) })
    // the other kind than the theme's: the scheme's own variant of it (everforest/light), else the theme's
    // colours made over by mapstyle.py ("flip": a scheme with no such variant: nord, dracula)
    readonly property string colours: {
        if (mapLight === Theme.light) return JSON.stringify(themeColours);
        const want = mapLight ? "light" : "dark";
        const other = Theme.variantOf(want);
        const own = {};
        if (other) for (const k of roles) { const c = Theme.colourIn(other, k); if (c) own[k] = c }    // (none: mapstyle.py takes text's)
        if (own.bg && own.text) return JSON.stringify(own);
        return JSON.stringify(Object.assign({ flip: want }, themeColours));
    }
    readonly property bool wantsStyle: themed && hasVector && seen
    onWantsStyleChanged: if (wantsStyle) Atlas.makeStyle(colours)
    onColoursChanged: if (wantsStyle) Qt.callLater(() => Atlas.makeStyle(root.colours))
    readonly property string vectorStyle: themed && hasVector ? Atlas.styleFile : ""
    readonly property bool vectorNow: vectorStyle !== "" && Atlas.layer === "osm"
    Binding { target: Atlas; property: "vector"; value: root.vectorNow }
    readonly property var tilesPlugin: vectorNow ? vectorFor(vectorStyle) : pluginFor(Atlas.currentLayer)
    // one plugin a style (a theme): the newest two kept (a map may still hold the one before), older
    // ones destroyed: each theme switch made one more, kept while the bar ran
    // (changed in place, as `plugins`: this runs inside tilesPlugin's binding, and a new list would
    // tell that binding to run again: a binding loop)
    property var vectorKeys: []
    function vectorFor(file) {
        const key = "vector|" + file;
        if (!plugins[key]) {
            plugins[key] = vectorComp.createObject(root, { style: "file://" + file });
            vectorKeys.push(key);
            while (vectorKeys.length > 2) {
                const old = vectorKeys.shift();
                const p = plugins[old];
                delete plugins[old];
                if (p) Qt.callLater(() => p.destroy());
            }
        }
        return plugins[key];
    }
    Component {
        id: vectorComp
        Plugin {
            property string style
            name: "maplibre"
            PluginParameter { name: "maplibre.map.styles"; value: style }
        }
    }
    // who asks for the tiles: the name and page in elements/identity.json (a fork's own), as
    // identity.py's user_agent("atlas") gives the Python helpers; read before the first map is made
    BarFile { id: identityFile; path: Quickshell.shellPath("elements/identity.json") }
    readonly property string userAgent: {
        let d = {};
        try { d = JSON.parse(identityFile.text()) } catch (e) {}
        const page = Quickshell.env("OSTROBAR_CONTACT") || d.url || "";
        return (d.name || "ostrobar") + "-atlas" + (page ? ` (+${page})` : "");
    }
    Component {
        id: tilesComp
        Plugin {
            property string host
            property string cache
            property int cacheSize
            name: "osm"
            PluginParameter { name: "osm.useragent"; value: root.userAgent }
            PluginParameter { name: "osm.mapping.custom.host"; value: host }
            PluginParameter { name: "osm.mapping.providersrepository.disabled"; value: true }
            PluginParameter { name: "osm.mapping.copyright"; value: "© OpenStreetMap contributors" }
            PluginParameter { name: "osm.mapping.cache.directory"; value: cache }
            PluginParameter { name: "osm.mapping.cache.disk.size"; value: cacheSize }
        }
    }

    peekView: Component { Item {
        width: root.peekWidth; height: root.peekHeight
        readonly property Item searchInput: peekSearch.input
        CardHeading { pill: root; text: Atlas.place ? Atlas.place.name : (Atlas.you.name || Language.t("atlas.map")) }
        TextBox {   // typing here: the map opens, searching (the card's field takes the text over)
            id: peekSearch
            x: Theme.px(10); y: Theme.px(36); width: parent.width - Theme.px(20)
            placeholder: Theme.icon("search") + "  " + Language.t("atlas.search_a_place")
            onTextChanged: if (text !== "") { root.typed = text; root.searchFirst = true; root.pin() }
        }
        MapPane {
            x: Theme.px(10); y: peekSearch.y + peekSearch.height + Theme.px(8)
            width: parent.width - Theme.px(20); height: parent.height - y - Theme.px(30)
            tilePlugin: root.tilesPlugin
            maxZoom: Atlas.currentLayer.max
            darkTiles: root.darkTiles
            startZoom: Atlas.route ? 12 : 14
            interactive: false
        }
        Text {
            x: Theme.px(12); y: parent.height - Theme.px(24)
            width: parent.width - Theme.px(24); elide: Text.ElideRight
            text: Atlas.route ? Atlas.duration(Atlas.route.duration) + (Atlas.route.distance ? "  ·  " + Atlas.distance(Atlas.route.distance) : "")
                : Language.t("atlas.click_for_the_map")
            color: Atlas.route ? Theme.accent : Theme.textFaint
            font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    } }

    fullView: Component { Item {
        id: full
        readonly property Item searchItem: search
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        readonly property string cardLayout: "list"
        readonly property int sideW: Theme.px(360)

        CardHeading { pill: root; text: Atlas.place ? Atlas.place.name : Language.t("atlas.map") }
        CardHeaderRow {
            pill: root
            Text {
                visible: text !== ""
                anchors.verticalCenter: parent.verticalCenter
                text: Atlas.locating ? Language.t("atlas.finding_where_you_are") : Atlas.locateNote
                color: Theme.textFaint; font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            IconButton {   // start over: no place or route, the map on you (geoclue, else your home, else the bar's place)
                icon: Theme.icon("myLocation")
                hint: Language.t("atlas.start_over_where_you_are")
                onClicked: { full.searchItem.text = ""; Atlas.reset() }
            }
            IconButton {
                icon: root.fullscreen ? Theme.icon("fullscreenExit") : Theme.icon("fullscreen")
                hint: Language.t("atlas.full_screen")
                toggleable: true
                toggled: root.fullscreen
                onClicked: root.fullscreen = !root.fullscreen
            }
        }

        // ── the left side: search, the results or the place, the route ──
        Column {
            id: side
            x: Theme.px(14); y: Theme.px(44)
            width: full.sideW - Theme.px(14)
            readonly property string cardLayout: "list"    // ↓ from the search: its results, then the place
            spacing: Theme.space(1.5)
            TextBox {
                id: search
                width: parent.width
                placeholder: Theme.icon("search") + "  " + Language.t("atlas.search_a_place")
                // typed in the peek: that text, the cursor after it (the card may be made already, or just now)
                function takeTyped() { if (root.typed) { text = root.typed; root.typed = ""; input.cursorPosition = text.length } }
                Component.onCompleted: takeTyped()
                Connections { target: root; function onTypedChanged() { search.takeTyped() } }
                onTextChanged: Atlas.search(text, pane.map ? pane.map.center : Atlas.you)
                onAccepted: if (Atlas.results.length) choose(Atlas.results[0])
                onKey: e => { if (e.key === Qt.Key_Escape) { if (text) text = ""; else root.pinned = false; e.accepted = true } }
            }
            Text {
                visible: Atlas.searchError !== "" || (Atlas.query.length >= 3 && !Atlas.searching && !Atlas.results.length)
                width: parent.width; wrapMode: Text.Wrap
                text: Atlas.searchError || Language.t("atlas.nothing_found")
                color: Atlas.searchError ? Theme.error : Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            // results (while a search is going on)
            ListView {
                id: results
                visible: search.text.length >= 3 && Atlas.results.length > 0
                width: parent.width; height: Math.min(contentHeight, Theme.px(360))
                clip: true
                spacing: Theme.space(0.5)
                model: Atlas.results
                readonly property string cardLayout: "list"
                delegate: Rectangle {
                    id: rrow
                    required property var modelData
                    width: results.width; height: Theme.px(44); radius: Theme.px(8)
                    color: ra.containsMouse ? Theme.bgRaised : "transparent"
                    readonly property bool a11ySpeaks: true     // (its RowArea the stop, this what it says)
                    readonly property Item navUseGoesTo: root.placeItem     // chosen: on to the place
                    Accessible.role: Accessible.ListItem
                    Accessible.name: modelData.name + (modelData.detail ? ", " + modelData.detail : "")
                    Text {
                        x: Theme.px(8); y: Theme.px(5); width: parent.width - Theme.px(16); elide: Text.ElideRight
                        text: Theme.icon("mapMarker") + "  " + rrow.modelData.name
                        color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("body")
                    }
                    Text {
                        x: Theme.px(8); y: Theme.px(24); width: parent.width - Theme.px(16); elide: Text.ElideRight
                        text: rrow.modelData.detail
                        color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    RowArea { id: ra; onClicked: full.choose(rrow.modelData) }
                }
            }
            // the place chosen
            Column {
                visible: !!Atlas.place && !results.visible
                width: parent.width
                spacing: Theme.space(1)
                Item {      // its name, ⌂ beside it: this place as your home (bar-wide: departures, leave in time)
                    width: parent.width; height: Math.max(placeName.height, homeBtn.height)
                    Text {
                        id: placeName
                        width: parent.width - homeBtn.width - Theme.space(1); wrapMode: Text.Wrap
                        anchors.verticalCenter: parent.verticalCenter
                        text: Atlas.place ? Atlas.place.name : ""
                        color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
                        readonly property bool navStop: visible
                        readonly property bool a11ySpeaks: true
                        Component.onCompleted: root.placeItem = this
                        Accessible.role: Accessible.Heading
                        Accessible.name: text + (Atlas.place?.detail ? ", " + Atlas.place.detail : "")
                    }
                    IconButton {
                        id: homeBtn
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        size: Theme.control
                        icon: Theme.icon("home")
                        readonly property bool isHome: !!Atlas.place && Atlas.isHome(Atlas.place.lat, Atlas.place.lon)
                        toggled: isHome
                        fg: isHome ? Theme.accent : Theme.textDim
                        hint: isHome ? Language.t("atlas.your_home") : Language.t("atlas.make_this_your_home")
                        onClicked: if (!isHome) Atlas.setHome(Atlas.place.name, Atlas.place.lat, Atlas.place.lon)
                    }
                }
                Text {
                    visible: text !== ""
                    width: parent.width; wrapMode: Text.Wrap
                    text: Atlas.place?.detail ?? ""
                    color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                Text {
                    text: Atlas.place ? Atlas.place.lat.toFixed(5) + ", " + Atlas.place.lon.toFixed(5) : ""
                    color: Theme.textFaint; font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                }
                // a route there: from the bar's place, or a start you chose (✕: the bar's place again)
                Item {
                    width: parent.width; height: Math.max(startText.implicitHeight, Theme.px(22))
                    Text {
                        id: startText
                        width: parent.width - (clearStart.visible ? clearStart.width + Theme.px(6) : 0); wrapMode: Text.Wrap
                        anchors.verticalCenter: parent.verticalCenter
                        text: Language.t("atlas.route_here_from", { place: (Atlas.from ?? Atlas.you).name || Language.t("atlas.your_place") })
                        color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                    Chip {
                        id: clearStart
                        visible: !!Atlas.from
                        anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                        height: Theme.px(22); toggles: false
                        text: "✕"
                        accessibleName: Language.t("atlas.start_from_your_place_again")
                        onClicked: Atlas.setStart(null)
                    }
                }
                CardRow {
                    spacing: Theme.space(1)
                    Repeater {
                        model: [["car", "car", Language.t("atlas.by_car")], ["bike", "bike", Language.t("atlas.by_bike")], ["walk", "walk", Language.t("atlas.on_foot")], ["transit", "bus", Language.t("atlas.public_transport")]]
                        Chip {
                            required property var modelData
                            height: Theme.px(24)
                            text: Theme.icon(modelData[1])
                            accessibleName: modelData[2]
                            selected: !!Atlas.route && Atlas.mode === modelData[0]
                            accent: Theme.accent
                            onClicked: Atlas.plan(modelData[0])
                        }
                    }
                }
                Chip {     // this place as the start of the next route (then choose where to)
                    visible: !!Atlas.place && !(Atlas.from && Atlas.from.lat === Atlas.place.lat && Atlas.from.lon === Atlas.place.lon)
                    height: Theme.px(24); toggles: false
                    text: Theme.icon("route") + "  " + Language.t("atlas.start_here")
                    accessibleName: Language.t("atlas.start_the_route_here")
                    onClicked: Atlas.setStart(Atlas.place)
                }
                SendTo { from: "atlas"; width: parent.width; parcel: Atlas.place ? Share.geo(Atlas.place.lat, Atlas.place.lon, Atlas.place.name) : null; except: "atlas.show" }
            }
            // the route
            Text {
                visible: Atlas.routing || Atlas.routeError !== ""
                width: parent.width; wrapMode: Text.Wrap
                text: Atlas.routing ? Language.t("atlas.finding_a_route") : Atlas.routeError
                color: Atlas.routeError ? Theme.error : Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }
            Column {
                visible: !!Atlas.route
                width: parent.width
                spacing: Theme.space(1)
                Text {
                    readonly property bool navStop: visible
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.StaticText
                    Accessible.name: text
                    text: Atlas.route ? Atlas.duration(Atlas.route.duration) + (Atlas.route.distance ? "  ·  " + Atlas.distance(Atlas.route.distance) : "") : ""
                    color: Theme.accent; font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
                }
                ListView {     // turn by turn, or the public transport's legs
                    id: steps
                    width: parent.width
                    height: Math.min(contentHeight, full.height - y - Theme.px(320))
                    clip: true
                    spacing: Theme.space(0.5)
                    readonly property string cardLayout: "list"
                    model: Atlas.route ? (Atlas.route.legs.length ? Atlas.route.legs : Atlas.route.steps) : []
                    delegate: Text {
                        required property var modelData
                        width: steps.width; wrapMode: Text.Wrap
                        readonly property bool navStop: true
                        readonly property bool a11ySpeaks: true
                        Accessible.role: Accessible.ListItem
                        Accessible.name: text
                        text: modelData.text !== undefined
                            ? modelData.text + (modelData.distance ? "  (" + Atlas.distance(modelData.distance) + ")" : "")
                            : (modelData.mode === "WALK" ? Theme.icon("walk") + "  " + Language.t("atlas.walk_to", { to: modelData.to || Atlas.place?.name || Language.t("atlas.the_place") })
                               : Theme.icon("bus") + "  " + (modelData.line ? modelData.line + " " : "") + (modelData.headsign ? "→ " + modelData.headsign + ": " : "")
                                 + (modelData.from || Language.t("atlas.the_start")) + " → " + (modelData.to || Atlas.place?.name || Language.t("atlas.the_place")))
                              + "  " + (modelData.start ? Qt.formatTime(new Date(modelData.start), "hh:mm") : "")
                        color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }
        }
        function choose(p) {
            Atlas.choose(p);
            search.text = "";
            pane.map.center = QtPositioning.coordinate(p.lat, p.lon);
            pane.map.zoomLevel = Math.max(pane.map.zoomLevel, 15);
        }

        // the map's layers (Atlas.layers; the setting "layers" says which), above it
        Flow {      // (wraps in a narrow card: beside another)
            id: layerRow
            readonly property string cardLayout: "row"
            x: full.sideW + Theme.px(8); y: Theme.px(40)
            width: full.width - x - Theme.px(12)
            spacing: Theme.space(1)
            Repeater {
                model: root.layerChoice.length > 1 ? root.layerChoice : []
                Chip {
                    required property var modelData
                    height: Theme.px(24)
                    text: Theme.icon(modelData.icon) + "  " + modelData.name
                    accessibleName: Language.t("atlas.map_layer", { name: modelData.name })
                    selected: Atlas.layer === modelData.id
                    accent: Theme.accent
                    onClicked: Atlas.layer = modelData.id
                }
            }
            Item { width: Theme.px(10); height: 1; visible: root.layerChoice.length > 1 }    // (apart from the layers)
            // light or dark, or as the theme (Atlas.scheme: kept while the bar runs)
            Repeater {
                model: [
                    { id: "auto", name: Language.t("atlas.auto"), icon: (b => Array.isArray(b) ? b[1] : b)(Theme.icon("brightness")) },
                    { id: "light", name: Language.t("atlas.light"), icon: Theme.icon("weatherClear") },
                    { id: "dark", name: Language.t("atlas.dark"), icon: Theme.icon("weatherClearNight") }
                ]
                Chip {
                    required property var modelData
                    height: Theme.px(24)
                    text: modelData.icon + "  " + modelData.name
                    accessibleName: Language.t("atlas.map_colours", { name: modelData.name })
                    selected: root.schemeNow === modelData.id
                    accent: Theme.accent
                    onClicked: Atlas.scheme = modelData.id
                }
            }
        }
        MapPane {
            id: pane
            x: full.sideW + Theme.px(8); y: layerRow.y + layerRow.height + Theme.px(8)
            remember: true
            width: full.width - x - Theme.px(12); height: full.height - y - Theme.px(12)
            tilePlugin: root.tilesPlugin
            maxZoom: Atlas.currentLayer.max
            darkTiles: root.darkTiles
            startZoom: root.zoom
            home: Atlas.place ?? Atlas.you
        }
    } }
}
