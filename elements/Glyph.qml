import QtQuick

// A pill's text and icons: InkText (sized by what it draws, so a pill has the same room on both sides)
// in the bar's font. Use it for everything a pill's tab shows (tests/layout_test.py checks).
//     tab: Glyph { y: Math.round((parent.height - implicitHeight) / 2); text: Theme.icon("power"); icon: true }
// On a side bar (its pill's upright slot says how many characters a row: `sideChars`, CardPill /
// ButtonPill) the text stands upright in rows: split at spaces and separators, a time hours over
// minutes ("21:34": 21 / 34), a date's parts with a dot between ("2026-11-30": 20 / 26 / · / 11 /
// · / 30), a number longer than a row in pieces; words only up to three rows. What doesn't fit that
// way scrolls along one row, as the music pill's title does. An icon is one row as it is.
Item {
    id: g
    property string text
    property color color: Theme.text
    property bool icon: false     // an icon: Theme.iconSize, a little bigger than the text
    property alias font: ink.font
    readonly property real contentHeight: ink.contentHeight
    // steadyDigits: as wide as the widest digits make it (a top or bottom bar), the text in the middle:
    // a time, a date, a countdown keeps its width as its digits change, so nothing beside it moves.
    // (Ink, not advance: in a monospaced font too a "1" draws narrower at an edge than a "0". The digits
    // at the two ends decide it; measured again only when the text's shape changes, not its digits.)
    property bool steadyDigits: false
    readonly property string digitShape: steadyDigits ? text.replace(/\d/g, "0") : ""
    FontMetrics { id: measure; font: ink.font }
    readonly property real steadyWidth: {
        const s = digitShape, first = s.search(/\d/), last = s.lastIndexOf("0");
        if (first < 0) return 0;
        let w = 0;
        for (let a = 0; a < 10; a++)
            for (let b = 0; b < (last > first ? 10 : 1); b++) {
                let t = s.slice(0, first) + a + s.slice(first + 1);
                if (last > first) t = t.slice(0, last) + b + t.slice(last + 1);
                w = Math.max(w, measure.tightBoundingRect(t).width);
            }
        return Math.ceil(w);
    }

    // the side bar's rows: from the nearest upright slot (0 characters: a top or bottom bar)
    readonly property Item slot: { let p = parent; while (p && p.sideChars === undefined) p = p.parent; return p }
    readonly property int rowChars: slot ? slot.sideChars : 0
    readonly property var rows: rowChars > 0 ? rowsOf(text, rowChars) : null
    readonly property bool scrolls: rowChars > 0 && rows === null && text !== ""
    function rowsOf(t, n) {
        // (a percentage's sign goes on a side bar: the number says it, a screen reader hears it all)
        t = String(t ?? "").replace(/(\d)\s*%/g, "$1").trim();
        if (icon || [...t].length <= n) return [t];
        const out = [];
        let words = 0;                                                      // rows of letters (at most 3)
        for (const word of t.split(/\s+/)) {
            const parts = word.split(/([:\-./])/);
            parts.forEach((p, i) => {
                if (p === "") return;
                if (p === ":") return;                                          // a time: hours over minutes
                if ("-./".includes(p)) {                                        // a date's (or a version's) parts
                    if (/\d$/.test(parts[i - 1] ?? "") && /^\d/.test(parts[i + 1] ?? "")) out.push("·");
                    else out.push(p);
                    return;
                }
                if (/^\d+$/.test(p)) { for (let k = 0; k < p.length; k += n) out.push(p.slice(k, k + n)); return }
                if (/\p{L}{2,}/u.test(p)) words++;
                out.push(p);
            });
        }
        if (out.some(r => [...r].length > n)) return null;
        if (words > 3) return null;
        return out;
    }

    width: implicitWidth; height: implicitHeight
    implicitWidth: scrolls ? Math.min(slot.width, ticker.implicitWidth) : rows ? Math.ceil(stack.width) : Math.max(ink.implicitWidth, steadyWidth)
    implicitHeight: scrolls ? ticker.implicitHeight : rows ? Math.ceil(stack.height) : ink.implicitHeight

    InkText {       // a top or bottom bar: the text as it is
        id: ink
        x: g.steadyDigits ? Math.round((g.width - implicitWidth) / 2) : 0
        visible: !g.rows && !g.scrolls
        text: g.text
        color: g.color
        font.family: Theme.font; font.pixelSize: g.icon ? Theme.iconSize : Theme.fontSize
    }
    Column {        // a side bar: rows, each centred by what it draws (as a Glyph on a top bar)
        id: stack
        visible: !!g.rows
        x: Math.round((g.width - width) / 2)
        Repeater {
            model: g.rows ?? []
            InkText {
                required property string modelData
                x: Math.round((stack.width - implicitWidth) / 2)
                text: modelData
                color: g.color
                font: ink.font
            }
        }
    }
    MarqueeText {   // a side bar, and it doesn't fit as rows: along one row
        id: ticker
        visible: g.scrolls
        width: g.width
        text: g.scrolls ? g.text : ""
        color: g.color
        fontFamily: ink.font.family; pixelSize: ink.font.pixelSize; bold: ink.font.bold
        running: visible
    }
}
