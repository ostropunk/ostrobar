import QtQuick
import QtQuick.Shapes
import QtLocation
import QtPositioning
import Quickshell
import qs.elements
import qs.pills.atlas

// AtlasPill: a map (OpenStreetMap), places searched as you type, routes by car, bike, on foot and by public
// transport, a place sent on (Share: the phone, the browser, other pills) and places from them shown.
//   pill   : a map glyph
//   click  : the map over the whole screen (like the mail client): search and the place or the route on the
//            left, the map on the right. Right click on the map: what's there. Esc closes; / searches.
// A dark theme darkens the map's own tiles (shaders/dark.frag); the route and the marker stay in the theme.
// Backend: Atlas.qml → scripts/atlas.py. Settings: AtlasConfig.json.
CardPill {
    id: root
    accessibleName: L.t("Map")

    // ── settings (AtlasConfig.json; config.json "atlas") ──
    property string tiles: "https://tile.openstreetmap.org/"
    property bool darken: true
    property int zoom: 14

    fullStyle: "panel"
    panelAlign: "bar"
    fullWidth: (window?.width ?? 2560) - Theme.px(24)
    fullHeight: (window?.screen?.height ?? 1440) - Theme.barHeight - Theme.panelGap - Theme.panelMargin
    onModeChanged: if (mode === 2) root.takeFocus()
    Connections { target: Atlas; function onShowRequested() { if (root.here) root.pinned = true } }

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
        else if (e.key === Qt.Key_Slash && full) full.searchItem.input.forceActiveFocus();
        else return;
        e.accepted = true;
    }

    // ── the map's tiles: the plugin "osm" with a tile address of its own (the last map type: custom) ──
    Plugin {
        id: tilesPlugin
        name: "osm"
        PluginParameter { name: "osm.useragent"; value: "ostrobar-atlas (+https://github.com/ostropunk/ostrobar)" }
        PluginParameter { name: "osm.mapping.custom.host"; value: root.tiles }
        PluginParameter { name: "osm.mapping.providersrepository.disabled"; value: true }
        PluginParameter { name: "osm.mapping.copyright"; value: "© OpenStreetMap contributors" }
    }

    fullView: Component { Item {
        id: full
        readonly property Item searchItem: search
        width: parent ? parent.width : 0
        height: parent ? parent.height : 0
        readonly property string cardLayout: "list"
        readonly property int sideW: Theme.px(360)

        CardHeading { pill: root; text: Atlas.place ? Atlas.place.name : L.t("Map") }

        // ── the left side: search, the results or the place, the route ──
        Column {
            id: side
            x: Theme.px(14); y: Theme.px(44)
            width: full.sideW - Theme.px(14)
            spacing: Theme.space(1.5)
            TextBox {
                id: search
                width: parent.width
                placeholder: Theme.icon("search") + "  " + L.t("Search a place")
                onTextChanged: Atlas.search(text, view.map.center)
                onAccepted: if (Atlas.results.length) choose(Atlas.results[0])
                onKey: e => { if (e.key === Qt.Key_Escape) { if (text) text = ""; else root.pinned = false; e.accepted = true } }
            }
            Text {
                visible: Atlas.searchError !== "" || (Atlas.query.length >= 3 && !Atlas.searching && !Atlas.results.length)
                width: parent.width; wrapMode: Text.Wrap
                text: Atlas.searchError || L.t("Nothing found")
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
                    readonly property bool navStop: true
                    readonly property bool a11ySpeaks: true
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
                Text {
                    width: parent.width; wrapMode: Text.Wrap
                    text: Atlas.place ? Atlas.place.name : ""
                    color: Theme.text; font.family: Theme.font; font.pixelSize: Theme.fs("medium"); font.bold: true
                    readonly property bool navStop: visible
                    readonly property bool a11ySpeaks: true
                    Accessible.role: Accessible.Heading
                    Accessible.name: text + (Atlas.place?.detail ? ", " + Atlas.place.detail : "")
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
                // a route there: from the bar's place (or a start you chose), by …
                Text {
                    text: L.t("Route here from %1", (Atlas.from ?? Atlas.home).name || L.t("your place"))
                    width: parent.width; wrapMode: Text.Wrap
                    color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                }
                CardRow {
                    spacing: Theme.space(1)
                    Repeater {
                        model: [["car", "car", L.t("By car")], ["bike", "bike", L.t("By bike")], ["walk", "walk", L.t("On foot")], ["transit", "bus", L.t("Public transport")]]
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
                SendTo { width: parent.width; parcel: Atlas.place ? Share.geo(Atlas.place.lat, Atlas.place.lon, Atlas.place.name) : null; except: "atlas.show" }
            }
            // the route
            Text {
                visible: Atlas.routing || Atlas.routeError !== ""
                width: parent.width; wrapMode: Text.Wrap
                text: Atlas.routing ? L.t("Finding a route…") : Atlas.routeError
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
                            : (modelData.mode === "WALK" ? Theme.icon("walk") + "  " + L.t("Walk to %1", modelData.to || Atlas.place?.name || L.t("the place"))
                               : Theme.icon("bus") + "  " + (modelData.line ? modelData.line + " " : "") + (modelData.headsign ? "→ " + modelData.headsign + ": " : "")
                                 + (modelData.from || L.t("the start")) + " → " + (modelData.to || Atlas.place?.name || L.t("the place")))
                              + "  " + (modelData.start ? Qt.formatTime(new Date(modelData.start), "hh:mm") : "")
                        color: Theme.textSoft; font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }
        }
        // a route found: the map shows all of it
        Connections {
            target: Atlas
            function onRouteChanged() {
                const sh = Atlas.route?.shape ?? [];
                if (!sh.length) return;
                const lats = sh.map(p => p[0]), lons = sh.map(p => p[1]);
                view.map.fitViewportToGeoShape(QtPositioning.rectangle(
                    QtPositioning.coordinate(Math.max(...lats), Math.min(...lons)),
                    QtPositioning.coordinate(Math.min(...lats), Math.max(...lons))), Theme.px(60));
            }
        }
        function choose(p) {
            Atlas.choose(p);
            search.text = "";
            view.map.center = QtPositioning.coordinate(p.lat, p.lon);
            view.map.zoomLevel = Math.max(view.map.zoomLevel, 15);
        }

        // ── the map ──
        Item {
            id: mapArea
            x: full.sideW + Theme.px(8); y: Theme.px(40)
            width: full.width - x - Theme.px(12); height: full.height - y - Theme.px(12)
            clip: true
            Rectangle { anchors.fill: parent; radius: Theme.px(10); color: Theme.bgRaised }
            MapView {
                id: view
                anchors.fill: parent
                map.plugin: tilesPlugin
                map.activeMapType: map.supportedMapTypes[map.supportedMapTypes.length - 1]
                map.copyrightsVisible: false            // (said below, legibly, in the theme)
                map.zoomLevel: root.zoom
                map.center: QtPositioning.coordinate(Atlas.place ? Atlas.place.lat : Atlas.home.lat, Atlas.place ? Atlas.place.lon : Atlas.home.lon)
                // a dark theme: the tiles darkened (light ↔ dark, each colour back to its own hue)
                layer.enabled: root.darken && !Theme.light
                layer.effect: ShaderEffect {
                    property real dim: 0.92
                    fragmentShader: Qt.resolvedUrl("shaders/dark.frag.qsb")
                }
                TapHandler {   // right click: what's there
                    acceptedButtons: Qt.RightButton
                    onTapped: ev => { const c = view.map.toCoordinate(ev.position, false); Atlas.whatsHere(c.latitude, c.longitude) }
                }
            }
            // over the map, not in it (the dark tiles' effect would turn them too): the route and the place
            readonly property var mapState: [view.map.center, view.map.zoomLevel, view.map.width, view.map.height, view.map.bearing]
            function at(lat, lon) { mapState; return view.map.fromCoordinate(QtPositioning.coordinate(lat, lon), false) }
            Shape {
                anchors.fill: parent
                visible: !!Atlas.route
                preferredRendererType: Shape.CurveRenderer
                ShapePath {
                    strokeColor: Theme.accent
                    strokeWidth: Theme.px(5)
                    fillColor: "transparent"
                    capStyle: ShapePath.RoundCap
                    joinStyle: ShapePath.RoundJoin
                    PathPolyline { path: Atlas.route ? Atlas.route.shape.map(p => mapArea.at(p[0], p[1])) : [] }
                }
            }
            Text {
                visible: !!Atlas.place
                readonly property point p: Atlas.place ? mapArea.at(Atlas.place.lat, Atlas.place.lon) : Qt.point(-100, -100)
                x: p.x - width / 2; y: p.y - height + Theme.px(4)
                text: Theme.icon("mapMarker")
                color: Theme.error
                style: Text.Outline; styleColor: Theme.bgSolid
                font.family: Theme.font; font.pixelSize: Theme.px(34)
            }
            // the sources, as their terms ask: always there, legible
            Rectangle {
                anchors.right: parent.right; anchors.bottom: parent.bottom; anchors.margins: Theme.px(6)
                width: credits.width + Theme.px(12); height: credits.height + Theme.px(6); radius: Theme.px(4)
                color: Theme.see(Theme.bg)
                Text {
                    id: credits
                    anchors.centerIn: parent
                    textFormat: Text.StyledText
                    linkColor: Theme.textSoft
                    text: ((Atlas.route?.credits ?? []).length ? Atlas.route.credits : [{ text: "© OpenStreetMap contributors", url: "https://www.openstreetmap.org/copyright" }])
                        .map(c => '<a href="' + c.url + '">' + c.text + '</a>').join("  ·  ")
                    color: Theme.textSoft
                    font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
                    onLinkActivated: url => { if (/^https:\/\//.test(url)) Qt.openUrlExternally(url) }
                }
            }
        }
    } }
}
