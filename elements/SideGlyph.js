.pragma library
// A side bar's tabs (CardPill, ButtonPill): a pill there shows its glyphs alone, unless it keeps its
// text (`sideText`; Glyph leaves the rest out). One left with nothing shows its name's first letter.

// whether a Glyph on show somewhere in a tab left text out (read in a binding: it follows the Glyphs).
// (A hidden one doesn't count: the lock key's empty label, under a keycap of its own drawing)
function lostIn(item) {
    for (const c of item?.children ?? []) if (c.visible !== false && (c.lost === true || lostIn(c))) return true;
    return false;
}
// the first letter of a pill's name, as people read it ("Workspaces" → "W")
function letterOf(name) {
    const c = [...String(name ?? "").trim()][0] ?? "?";
    return c.toLocaleUpperCase();
}
