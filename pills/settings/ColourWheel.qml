import QtQuick
import qs.elements
import "../../elements/ThemeMaker.js" as ThemeMaker

// A colour wheel in OKLCH, for the theme editor's colour box (ThemeEditor.qml): round the wheel the hue,
// out from the middle how colourful, as a share of the most the screen can show at that lightness and
// hue (ThemeMaker.maxChroma), so the whole disc is colours the screen shows, grey in the middle, the
// purest on the rim. The lightness is set beside it (the wheel is drawn again for it).
// A click or a drag picks (`picked(hue, rim)`). The keyboard: a stop of the bar's navigation like a
// slider (navAdjust): ←/→ turn the hue. Like Slider it never takes Qt's focus itself (activeFocusOnTab,
// a key handler): Tab out of a field then moved the focus onto it behind the navigation's back.
// Its own file: an inline component new in an update isn't found.
Item {
    id: wheel
    property real lightness: 0.7
    property real hue: 0            // degrees
    property real rim: 0.5          // 0 grey … 1 the most colourful the screen shows
    property string accessibleName: ""
    property string accessibleValue: ""
    signal picked(real hue, real rim)

    implicitWidth: Theme.px(170); implicitHeight: implicitWidth
    Accessible.role: Accessible.Dial
    Accessible.name: Accessibility.label(accessibleName, accessibleValue)
    readonly property bool a11ySpeaks: true
    // ←/→ with the bar's keyboard navigation (BarNav.qml, as a slider): the hue a step round
    function navAdjust(d) { picked((hue + d * 5 + 360) % 360, rim) }
    // the bar's keyboard ring: a circle round the wheel, not a box
    readonly property real navRingRadius: width / 2 + Theme.px(3)

    Canvas {
        id: disc
        anchors.fill: parent
        // drawn again once the lightness rests (a slider sends many)
        Timer { id: redraw; interval: 40; onTriggered: disc.requestPaint() }
        Connections { target: wheel; function onLightnessChanged() { redraw.restart() } }
        onWidthChanged: redraw.restart()
        // The pixels are worked out once per lightness and size and kept: Qt calls onPaint again by
        // itself whenever the part of the canvas on screen changes, every frame while ⚙'s page scrolls,
        // and working out ~23 000 pixels each time kept the bar busy for good (2026-12-12, found by
        // the VM test runner's stack). A repaint now only puts the kept picture back.
        // drawImage, not putImageData: on an NVIDIA card (Qt 6.12, 2026-12-14) putImageData drew
        // nothing at all, every render target and strategy, and the wheel stayed empty; drawImage of the
        // same ImageData shows (the canvas is cleared first, so drawing over it gives the same pixels).
        property var kept: null
        property real keptL: -1
        property int keptN: 0
        onPaint: {
            const ctx = getContext("2d");
            const n = Math.floor(width);
            if (n < 4) return;
            ctx.clearRect(0, 0, width, height);
            if (kept && keptL === wheel.lightness && keptN === n) { ctx.drawImage(kept, 0, 0); return }
            // the blank picture: the canvas just cleared, not a new one (a Qt fault that ends in the bar standing
            // still: docs/developing.md's pitfalls, tests/qmljs_test.py)
            const img = ctx.getImageData(0, 0, n, n);
            const L = wheel.lightness, R = n / 2;
            const rims = [];
            for (let h = 0; h < 360; h++) rims.push(ThemeMaker.maxChroma(L, h));
            const to255 = v => Math.round(Math.max(0, Math.min(1, v)) * 255);
            for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
                const dx = (x + 0.5 - R) / R, dy = (y + 0.5 - R) / R;
                const d = Math.sqrt(dx * dx + dy * dy);
                const i = (y * n + x) * 4;
                if (d > 1 + 1 / R) { img.data[i + 3] = 0; continue }
                let h = Math.atan2(-dy, dx) * 180 / Math.PI; if (h < 0) h += 360;
                const rgb = ThemeMaker.oklchToRgbRaw(L, Math.min(d, 1) * rims[Math.round(h) % 360], h);
                img.data[i] = to255(rgb[0]); img.data[i + 1] = to255(rgb[1]); img.data[i + 2] = to255(rgb[2]);
                img.data[i + 3] = Math.round(255 * Math.max(0, Math.min(1, (1 - d) * R + 1)));   // a soft edge
            }
            ctx.drawImage(img, 0, 0);
            kept = img; keptL = L; keptN = n;
        }
    }
    // where the colour is: a ring, dark on a light colour and light on a dark one
    Rectangle {
        readonly property real r: wheel.width / 2
        width: Theme.px(14); height: width; radius: width / 2
        x: r + wheel.rim * r * Math.cos(wheel.hue * Math.PI / 180) - width / 2
        y: r - wheel.rim * r * Math.sin(wheel.hue * Math.PI / 180) - height / 2
        color: "transparent"
        border.width: Theme.px(2)
        // (black or white on purpose, not the theme's roles: it has to show on any colour of the wheel,
        // and the theme's own colours are the ones being changed under it)
        border.color: wheel.lightness > 0.6 ? "#000000" : "#ffffff"
    }
    MouseArea {
        anchors.fill: parent
        preventStealing: true
        cursorShape: Qt.CrossCursor
        function at(mx, my) {
            const R = wheel.width / 2, dx = (mx - R) / R, dy = (my - R) / R;
            let h = Math.atan2(-dy, dx) * 180 / Math.PI; if (h < 0) h += 360;
            wheel.picked(h, Math.min(1, Math.sqrt(dx * dx + dy * dy)));
        }
        onPressed: m => at(m.x, m.y)
        onPositionChanged: m => { if (pressed) at(m.x, m.y) }
    }
}
