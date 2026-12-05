import QtQuick
import QtQuick.Shapes
import QtLocation
import QtPositioning
import qs.elements
import qs.pills.atlas

// The atlas pill's map: the layer's tiles (darkened in a dark theme: shaders/dark.frag), the route and
// the place over it (not in it: the tiles' effect would turn them too), and the sources' credits, always
// shown. The card's and the peek's (a file of its own: an inline component wasn't found after a hot reload).
// Another layer is another plugin, and a map's plugin is set once: the map is made anew, where it was.
Item {
    id: mapArea
    property var tilePlugin
    property int maxZoom: 19                // the layer's closest (its server has no tiles past it)
    property bool darkTiles: true
    property int startZoom: 14
    property bool interactive: true
    // the card's: its view kept for the session (Atlas.view), the map opens where you left it
    property bool remember: false
    readonly property var map: view.item ? view.item.map : null
    clip: true

    // ── where it looks: the view left this session (the card), else the route, all of it, else the place,
    // else you; then it follows what comes (a place: there; a route: all of it) ──
    function fitRoute() {
        const sh = Atlas.route?.shape ?? [];
        if (!map || !sh.length || width < Theme.px(100) || height < Theme.px(100)) return false;
        const lats = sh.map(p => p[0]), lons = sh.map(p => p[1]);
        mapArea.map.fitViewportToGeoShape(QtPositioning.rectangle(
            QtPositioning.coordinate(Math.max(...lats), Math.min(...lons)),
            QtPositioning.coordinate(Math.min(...lats), Math.max(...lons))), Math.min(width, height) * 0.12);
        return true;
    }
    function centre(p, zoom) {
        if (!map) return;
        mapArea.map.center = QtPositioning.coordinate(p.lat, p.lon);
        if (zoom !== undefined) mapArea.map.zoomLevel = zoom;
    }
    // what it opens on (before its size has settled: the route is fitted once it has, settle below)
    function opening() {
        if (remember && Atlas.view) centre(Atlas.view, Atlas.view.zoom);
        else centre(Atlas.place ?? Atlas.you, startZoom);
    }
    property bool settled: false
    Timer {   // its size settled (a card grows open): the route fitted to it, and from now on the view kept
        id: settle
        interval: 150
        onTriggered: {
            if (!(mapArea.remember && Atlas.view)) mapArea.fitRoute();
            mapArea.settled = true;
            mapArea.keep();
        }
    }
    onWidthChanged: if (!settled) settle.restart()
    onHeightChanged: if (!settled) settle.restart()
    function keep() {
        if (!remember || !settled || !map) return;
        const c = mapArea.map.center;
        Atlas.view = { lat: c.latitude, lon: c.longitude, zoom: mapArea.map.zoomLevel };
    }
    Connections {
        target: mapArea.map
        function onCenterChanged() { mapArea.keep() }
        function onZoomLevelChanged() { mapArea.keep() }
    }
    Connections {
        target: Atlas
        // (later: a new place clears the route right after, and a place with a route is the route's to show)
        function onPlaceChanged() { Qt.callLater(() => { if (Atlas.place && !Atlas.route) { mapArea.centre(Atlas.place); mapArea.keep() } }) }
        function onRouteChanged() { if (mapArea.fitRoute()) mapArea.keep() }
        function onLocated() {
            if (!Atlas.here || !mapArea.map) return;
            mapArea.centre(Atlas.here, Math.max(mapArea.map.zoomLevel, 15));
            mapArea.keep();
        }
    }
    // the keyboard: a stop of its own (the card's), its keys its own: the arrows move the map a quarter of
    // it, Page Up / Page Down zoom, Home back to the place; Tab on to the next stop
    property var home: null                 // { lat, lon }: where Home goes
    property bool navStop: interactive
    readonly property bool a11ySpeaks: true
    Accessible.role: Accessible.Graphic
    Accessible.name: L.t("Map, zoom %1", Math.round(mapArea.map?.zoomLevel ?? 0))
    Accessible.description: L.t("Arrows move it, Page Up and Page Down zoom, Home goes back to the place")
    function navOwnKey(k) {
        if (!map) return false;
        const m = mapArea.map, dx = width / 4, dy = height / 4;
        if (k === Qt.Key_Left) m.pan(-dx, 0);
        else if (k === Qt.Key_Right) m.pan(dx, 0);
        else if (k === Qt.Key_Up) m.pan(0, -dy);
        else if (k === Qt.Key_Down) m.pan(0, dy);
        else if (k === Qt.Key_PageUp || k === Qt.Key_Plus || k === Qt.Key_Equal) m.zoomLevel = Math.min(m.maximumZoomLevel, Math.round(m.zoomLevel) + 1);
        else if (k === Qt.Key_PageDown || k === Qt.Key_Minus) m.zoomLevel = Math.max(m.minimumZoomLevel, Math.round(m.zoomLevel) - 1);
        else if (k === Qt.Key_Home && home) m.center = QtPositioning.coordinate(home.lat, home.lon);
        else return false;
        return true;
    }
    Rectangle { anchors.fill: parent; radius: Theme.px(10); color: Theme.bgRaised }
    // the map, made anew for another layer (its plugin): the view it had kept, else what it opens on
    property var was: null
    onTilePluginChanged: if (view.item) {
        was = { lat: map.center.latitude, lon: map.center.longitude, zoom: map.zoomLevel };
        view.active = false;
        view.active = true;
    }
    Loader {
        id: view
        anchors.fill: parent
        onLoaded: {
            if (mapArea.was) { mapArea.centre(mapArea.was, Math.min(mapArea.was.zoom, mapArea.maxZoom)); mapArea.was = null }
            else { mapArea.opening(); settle.restart() }
        }
        sourceComponent: MapView {
            map.plugin: mapArea.tilePlugin
            map.activeMapType: map.supportedMapTypes[map.supportedMapTypes.length - 1]
            map.maximumZoomLevel: mapArea.maxZoom
            map.copyrightsVisible: false            // (said below, legibly, in the theme)
            // a dark theme: the tiles darkened (light ↔ dark, each colour back to its own hue)
            layer.enabled: mapArea.darkTiles && !Theme.light
            enabled: mapArea.interactive          // (the peek's: a picture, the card's to move around)
            layer.effect: ShaderEffect {
                property real dim: 0.92
                fragmentShader: Qt.resolvedUrl("shaders/dark.frag.qsb")
            }
            TapHandler {   // right click: what's there
                acceptedButtons: Qt.RightButton
                onTapped: ev => { const c = mapArea.map.toCoordinate(ev.position, false); Atlas.whatsHere(c.latitude, c.longitude) }
            }
        }
    }
    // over the map, not in it (the dark tiles' effect would turn them too): the route and the place
    readonly property var mapState: map ? [map.center, map.zoomLevel, map.width, map.height, map.bearing] : []
    function at(lat, lon) { mapState; return map ? map.fromCoordinate(QtPositioning.coordinate(lat, lon), false) : Qt.point(-100, -100) }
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
    Rectangle {     // where you are (where am I: geoclue's, else the bar's place): a dot with a halo
        visible: !!Atlas.here
        readonly property point p: visible ? mapArea.at(Atlas.here.lat, Atlas.here.lon) : Qt.point(-100, -100)
        x: p.x - width / 2; y: p.y - height / 2
        width: Theme.px(30); height: width; radius: width / 2
        color: Qt.alpha(Theme.blue, 0.25)
        Rectangle {
            anchors.centerIn: parent
            width: Theme.px(14); height: width; radius: width / 2
            color: Theme.blue
            border.width: Theme.px(2); border.color: "white"
        }
    }
    Rectangle {     // where the route starts: a dot in the route's colour, ringed
        visible: !!Atlas.route && Atlas.route.shape.length > 0
        readonly property point p: visible ? mapArea.at(Atlas.route.shape[0][0], Atlas.route.shape[0][1]) : Qt.point(-100, -100)
        x: p.x - width / 2; y: p.y - height / 2
        width: Theme.px(14); height: width; radius: width / 2
        color: Theme.accent
        border.width: Theme.px(3); border.color: Theme.bgSolid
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
            // (several sources in a small map: on two lines, never past its edge)
            width: Math.min(implicitWidth, mapArea.width - Theme.px(24))
            wrapMode: Text.Wrap
            horizontalAlignment: Text.AlignRight
            textFormat: Text.StyledText
            linkColor: Theme.textSoft
            // the layer's, then the route's sources (each once)
            text: Atlas.currentLayer.credits.concat(Atlas.route?.credits ?? [])
                .filter((c, i, all) => all.findIndex(o => o.text === c.text) === i)
                .map(c => '<a href="' + c.url + '">' + c.text + '</a>').join("  ·  ")
            color: Theme.textSoft
            font.family: Theme.font; font.pixelSize: Theme.fs("tiny")
            onLinkActivated: url => { if (/^https:\/\//.test(url)) Qt.openUrlExternally(url) }
        }
    }
}
