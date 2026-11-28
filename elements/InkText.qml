import QtQuick

// Text sized by what it draws (its ink), not by its advance: a Nerd Font icon often reaches past its
// advance on one side, a letter has side bearings, so text laid out by the advance has more room on
// one side than the other. This one's ink starts at 0 and its implicitWidth is the ink's width, so
// whatever holds it (a pill: its inset on both sides) has the same room left and right.
// Works for any text, icons and words alike, in any script, with fallback fonts and emoji (Qt
// measures what it draws: tests/glyphs.sh checks that it still does). Glyph is this with the
// bar's font; this one doesn't need the theme (the test loads it on its own).
Text {
    id: t
    TextMetrics { id: ink; font: t.font; text: t.text }
    readonly property rect inkRect: ink.tightBoundingRect
    // past what reaches left of the origin; the right padding makes up the difference to the width
    // the text lays itself out with (contentWidth: not always the metrics' advance), less than
    // nothing where the ink is narrower
    leftPadding: -inkRect.x
    rightPadding: inkRect.width - contentWidth - leftPadding
    // (horizontally only: a line's height and baseline stay as for text, so it sits with words beside it)
}
