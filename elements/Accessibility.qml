pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// What a screen reader (Orca, over AT-SPI) hears of the bar. The building blocks in elements/ set
// their Accessible role and name from this, so a pill gets it mostly for free: a pill's
// `accessibleName` ("Weather") and what its tab shows now ("−1°") make "Weather: −1°".
Singleton {
    id: root
    // a screen reader listening (the accessibility bus's IsEnabled, set while Orca or another assistive
    // tool is there; a running Orca else): read as the keyboard navigation starts (BarNav.qml). With one,
    // a side bar keeps a top bar's keys: where the bar is matters less than the keys staying the same
    property bool reader: false
    function checkReader() { if (!readerCheck.running) readerCheck.running = true }
    Process {
        id: readerCheck
        command: ["sh", "-c", "busctl --user get-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled 2>/dev/null | grep -q true || pgrep -x orca >/dev/null"]
        onExited: code => root.reader = code === 0
    }
    // the text an item shows, its Text children's in order, without the icon glyphs (Nerd Font
    // characters in the private use areas say nothing aloud)
    function textOf(item) {
        if (!item) return "";
        const out = [];
        const walk = it => {
            if (!it || it.visible === false) return;
            if (typeof it.text === "string" && it.font !== undefined) {
                // (shown as rich text, a line break is <br> and a colour a <font>: their words only)
                const t = clean(it.text.replace(/<br\s*\/?>/gi, " ").replace(/<\/?(b|i|u|font|span|a|small|big)\b[^>]*>/gi, ""));
                if (t) out.push(t);
                return;         // (its text said: not again from what draws it inside, a Glyph's rows)
            }
            for (const c of it.children ?? []) walk(c);
        };
        walk(item);
        return out.join(" ");
    }
    function clean(s) {
        // (and the symbols used as icons: ⏻ ⏸ ⌛ … in U+2300–U+23FF)
        // (and invisible direction marks, U+2066–2069 and U+200E/F: Signal wraps names in them)
        return String(s ?? "").replace(/[\u{2066}-\u{2069}\u{200E}\u{200F}\u{2300}-\u{23FF}\u{E000}-\u{F8FF}\u{F0000}-\u{FFFFD}\u{100000}-\u{10FFFD}]/gu, "").replace(/\s+/g, " ").trim();
    }
    // what a screen reader says for an item it moves to: its name, on/off, what it does
    function spoken(item) {
        // the element itself (the keyboard navigation holds its mouse area); a text field speaks for
        // itself. (Reading .Accessible of any other item would put it in the tree, nameless.)
        const start = item;
        while (item && item.a11ySpeaks !== true && item.cursorVisible === undefined) item = item.parent;
        // not past the card into its pill (a morphing card, music's, sits inside it): no name of its own
        if (item && item !== start && item.peek !== undefined && item.tabRect !== undefined) item = null;
        // none: a pill's own row or button: the text it shows (its mouse area's, else its row's)
        if (!item) return start ? (textOf(start) || textOf(start.parent)) : "";
        const a = item.Accessible;
        const parts = [a.name];
        if (a.checkable) parts.push(a.checked ? Language.t("bar.on") : Language.t("bar.off"));
        if (a.description) parts.push(a.description);
        return parts.filter(s => s).join(", ");
    }
    // an input method (fcitx5, IBus) talks to the bar: the bar was started with QT_IM_MODULE(S) set (Qt
    // only uses Wayland's text input then). Typing with one needs no Hyprland focus grab (CardPill)
    readonly property bool inputMethod: !!(Quickshell.env("QT_IM_MODULE") || Quickshell.env("QT_IM_MODULES"))
    function isField(it) { return !!it && it.readOnly !== undefined && it.cursorVisible !== undefined && typeof it.selectAll === "function" }
    // "Name: what it shows" (either may be missing)
    function label(name, shows) {
        const n = clean(name), s = clean(shows);
        // (what it shows only when the name doesn't say it already: "Workspace 2", not "Workspace 2: 2")
        return n && s && !n.toLowerCase().includes(s.toLowerCase()) ? `${n}: ${s}` : n || s;
    }
}
