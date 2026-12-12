import QtQuick

// A pill's text and icons: InkText (sized by what it draws, so a pill has the same room on both sides)
// in the bar's font. Use it for everything a pill's tab shows (tests/layout_test.py checks).
//     tab: Glyph { y: Math.round((parent.height - implicitHeight) / 2); text: Theme.icon("power"); icon: true }
// On a side bar (its pill's upright slot says how many characters a row: `sideChars`, CardPill /
// ButtonPill) a pill shows its glyphs alone, the icon font's characters and Unicode's symbols (every
// theme's icons are: isGlyph), unless it keeps its text there (its `sideText`, ⚙ → Pills; the clock,
// weather, departures and workspaces do). Kept text stands upright in rows: split at spaces and
// separators, a time hours over minutes ("21:34": 21 / 34), a date's parts with a dot between
// ("2026-11-30": 20 / 26 / · / 11 / · / 30), a number longer than a row in pieces; words only up to
// three rows. Text that doesn't fit that way goes too: its glyphs alone, as with the text off. A
// Glyph left with nothing takes no room (CardPill / ButtonPill then show the pill's first letter).
Item {
    id: g
    property string text
    property color color: Theme.text
    property bool icon: false     // an icon: Theme.iconSize, a little bigger than the text
    // a pill's sign, whatever its characters (ButtonPill's icon, an icon): kept on a side bar
    property bool keep: icon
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
    readonly property bool textOn: !slot || slot.sideText !== false
    // its text as rows, when it keeps its text there and it fits (a sign always: `keep`); else its
    // glyphs alone, one row (or none)
    readonly property var fitted: rowChars > 0 && (textOn || keep) ? rowsOf(text, rowChars) : null
    readonly property string glyphs: rowChars > 0 && !fitted ? glyphsOf(text) : ""
    readonly property var rows: rowChars > 0 ? (fitted ?? (glyphs ? [glyphs] : [])) : null
    // text it had that the side bar leaves out (the pill's first letter stands in, if nothing's left)
    readonly property bool lost: rowChars > 0 && !fitted && glyphs !== String(text ?? "").replace(/\s+/g, "")
    // a glyph: the icon font's (Unicode's private use areas) or a symbol (arrows, technical, shapes,
    // dingbats, emoji: ⏻ ★); tests/themeglyphs_test.py checks every theme's icons are
    function isGlyph(c) { const o = c.codePointAt(0); return (o >= 0xE000 && o <= 0xF8FF) || o >= 0xF0000 || (o >= 0x2190 && o <= 0x2BFF) || (o >= 0x1F000 && o <= 0x1FAFF) }
    function glyphsOf(t) { return [...String(t ?? "")].filter(isGlyph).join("") }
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
                // (a word: two letters or more; not \p{L}, which Qt's JavaScript never matches)
                if ([...p].filter(c => !isGlyph(c) && c.toLowerCase() !== c.toUpperCase() || /[\u3040-\u9fff\uac00-\ud7af]/.test(c)).length >= 2) words++;
                out.push(p);
            });
        }
        if (out.some(r => [...r].length > n)) return null;
        if (words > 3) return null;
        return out;
    }

    width: implicitWidth; height: implicitHeight
    implicitWidth: rows ? (rows.length ? Math.ceil(stack.width) : 0) : Math.max(ink.implicitWidth, steadyWidth)
    implicitHeight: rows ? (rows.length ? Math.ceil(stack.height) : 0) : ink.implicitHeight

    InkText {       // a top or bottom bar: the text as it is
        id: ink
        x: g.steadyDigits ? Math.round((g.width - implicitWidth) / 2) : 0
        visible: !g.rows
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
}
