pragma Singleton
import QtQuick
import Quickshell

// Cards kept open beside another (Popover.pinBeside: the new card takes the grab; openBeside: it
// doesn't, you stay in the card you were in): a card opened from a card (the departures'
// trip sent to the map) leaves the first one open. Hyprland keeps one focus grab, and a new grab
// clears the one before, which closes its card: a card in `beside` stays when its grab is cleared,
// and the newest one holds the grab for them all.
//   a click outside → every card closes (the holder's grab is cleared, it closes the rest)
//   the holder closed by itself (Esc, its tab) → the last one beside takes the grab back
Singleton {
    id: root
    property var beside: []             // Popovers open without a grab of their own, oldest first
    property var holder: null           // the Popover whose grab keeps them open
    property var pinned: []             // every pinned Popover, in the order they were pinned

    function isBeside(p) { return beside.indexOf(p) >= 0 }
    // p is one of cards kept open together (it holds their grab, or is beside the one that does)
    function together(p) { return beside.length > 0 && (holder === p || isBeside(p)) }
    function setPinned(p, on) {
        pinned = on ? pinned.filter(x => x !== p).concat([p]) : pinned.filter(x => x !== p);
        if (!on) beside = beside.filter(x => x !== p);
    }
    // p opens beside the card that has the grab now, without one of its own (it keeps the grab and the
    // keyboard); false: no card is open, p opens as usual
    function add(p) {
        const owner = holder ?? [...pinned].reverse().find(x => x !== p && !isBeside(x)) ?? null;
        if (!owner) return false;
        holder = owner;
        beside = beside.filter(x => x !== p).concat([p]);
        return true;
    }
    // p is about to pin beside the cards pinned now: they stay, p holds the grab
    function join(p) {
        const now = pinned.filter(x => x !== p && !isBeside(x));
        beside = beside.concat(now);
        holder = p;
        for (const x of now) x.handOff();       // (their grab ends now: Hyprland may not clear it by itself)
    }
    // the holder closed: with `all` (a click outside) the cards beside close too; else the newest of
    // them holds the grab again
    function holderClosed(p, all) {
        if (holder !== p) return;
        holder = null;
        if (!beside.length) return;
        if (all) {
            const rest = beside;
            beside = [];
            for (const x of rest) x.unpin();
            return;
        }
        const next = beside[beside.length - 1];
        beside = beside.slice(0, -1);
        holder = beside.length ? next : null;
        next.regrab();
    }
    // p is going away (its pill taken off the bar): out of every list, as if it closed by itself (kept,
    // a later alone() called unpin() on what was gone)
    function forget(p) {
        if (holder === p) holderClosed(p, false);
        pinned = pinned.filter(x => x !== p);
        beside = beside.filter(x => x !== p);
        if (holder === p) holder = null;
    }
    // p alone: every other card closes, p holds the grab (it went fullscreen: they'd be under it)
    function alone(p) {
        const rest = pinned.filter(x => x !== p);
        beside = [];
        holder = null;
        for (const x of rest) x.unpin();
        if (p.handedOff) p.regrab();
    }
}
