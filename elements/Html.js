.pragma library
// Text with markup in it, made and read one way: HTML in a calendar's description, the little a notification
// may carry, GPX names.   import "../../elements/Html.js" as Html   (tests/html_test.js)

// text as it is, to put in a Text that draws markup (StyledText, RichText) or in XML: "a < b" → "a &lt; b"
function escape(s) {
    return String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

const NAMED = { amp: "&", lt: "<", gt: ">", quot: "\"", apos: "'", nbsp: " " };
// the other way, each once ("&amp;lt;" → "&lt;"): the named ones above and any by number; one it doesn't
// know stays as it is
function unescape(s) {
    return String(s ?? "").replace(/&(?:#(\d{1,7})|#x([\da-f]{1,6})|(\w{2,6}));/gi, (all, dec, hex, name) => {
        if (name) return NAMED[name.toLowerCase()] ?? all;
        const n = dec ? parseInt(dec, 10) : parseInt(hex, 16);
        return n === 160 ? " " : n > 0 && n <= 0x10ffff ? String.fromCodePoint(n) : all;
    });
}

// markup → what it says: a line for each <br>, paragraph, list item and the like, the other tags gone, the
// characters unescaped. Only what looks like a tag goes: "<me@example.org>" and "2 < 3 > 1" stay
function text(s) {
    return unescape(String(s ?? "")
        .replace(/<!--[\s\S]*?-->|<(style|script)\b[\s\S]*?<\/\1\s*>/gi, "")
        .replace(/<br\s*\/?>\n?|<\/(?:p|div|li|tr|ul|ol|table|h[1-6])\s*>/gi, "\n")
        .replace(/<\/?[a-z][a-z0-9]*(?:\s[^>]*)?\/?>/gi, ""))
        .replace(/\n{3,}/g, "\n\n").trim();
}
