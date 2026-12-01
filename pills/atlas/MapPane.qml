import QtQuick
import QtQuick.Shapes
import QtLocation
import QtPositioning
import qs.elements
import qs.pills.atlas

// The atlas pill's map: OpenStreetMap's tiles (darkened in a dark theme: shaders/dark.frag), the route and
// the place over it (not in it: the tiles' effect would turn them too), and the sources' credits, always
// shown. The card's and the peek's (a file of its own: an inline component wasn't found after a hot reload).
Item {
    id: mapArea
    property var tilePlugin
    property bool darkTiles: true
    property int startZoom: 14
    property bool interactive: true
    readonly property var map: view.map
    clip: true
    // the keyboard: a stop of its own (the card's), its keys its own: the arrows move the map a quarter of
    // it, Page Up / Page Down zoom, Home back to the place; Tab on to the next stop
    property var home: null                 // { lat, lon }: where Home goes
    property bool navStop: interactive
    readonly property bool a11ySpeaks: true
    Accessible.role: Accessible.Graphic
    Accessible.name: L.t("Map, zoom %1", Math.round(view.map.zoomLevel))
    Accessible.description: L.t("Arrows move it, Page Up and Page Down zoom, Home goes back to the place")
    function navOwnKey(k) {
        const m = view.map, dx = width / 4, dy = height / 4;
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
    MapView {
        id: view
        anchors.fill: parent
        map.plugin: mapArea.tilePlugin
        map.activeMapType: map.supportedMapTypes[map.supportedMapTypes.length - 1]
        map.copyrightsVisible: false            // (said below, legibly, in the theme)
        map.zoomLevel: mapArea.startZoom
        map.center: QtPositioning.coordinate(Atlas.place ? Atlas.place.lat : Atlas.home.lat, Atlas.place ? Atlas.place.lon : Atlas.home.lon)
        // a dark theme: the tiles darkened (light ↔ dark, each colour back to its own hue)
        layer.enabled: mapArea.darkTiles && !Theme.light
        enabled: mapArea.interactive          // (the peek's: a picture, the card's to move around)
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
