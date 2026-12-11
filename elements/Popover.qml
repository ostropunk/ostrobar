import QtQuick
import Quickshell
import Quickshell.Hyprland

// Hover to peek, click to pin: the open/close state shared by the bar's cards. Non-visual —
// the widget draws the box and the card, and tells this when the pointer enters or leaves.
//
//   hover   : resting on the box for `openDelay` opens the card (hoverOpen); leaving the
//             widget closes it after `closeDelay`, so a short slip outside doesn't
//   click   : pins it open with the keyboard; a click outside the bar (focus grab) or
//             Esc / another click closes it
//   after a pinned card closes under the pointer, it stays a box until the pointer leaves and comes back
//
// Typical use:
//   Popover { id: pop; window: root.barWindow }
//   property alias pinned: pop.pinned          (keeps root.pinned working for Bar.qml)
//   HoverHandler { onHoveredChanged: pop.hover(hovered) }
//   MouseArea { onClicked: if (pop.togglePin()) card.forceActiveFocus() }
Scope {
    id: pop
    required property var window
    property int openDelay: 180
    property int closeDelay: 400
    property bool canOpen: true         // false while the pointer is on something in the box
                                        // that shouldn't open the card (a pill, a play button…);
                                        // coming off it onto the rest of the box opens as usual
    property bool hoverOpens: true      // false: only a click (pin) opens it, resting on it doesn't
    property bool keepGrab: false       // hold the focus grab for something else too (a reply box)
    // no click-outside grab, the keyboard kept: with an input method (fcitx5, IBus), which a Hyprland
    // focus grab stops composing (CardPill closes on losing the keyboard instead)
    property bool grabHeld: false
    property bool grabPaused: false     // a window of the widget's own is up (a file picker): no focus
                                        // grab, so that window can take clicks, but the card stays pinned

    property bool hoverOpen: false
    property bool pinned: false
    property bool hoverSuppressed: false
    readonly property bool open: hoverOpen || pinned
    property bool hovered: false        // the pointer is over the widget (from hover())
    readonly property bool wantsKeyboard: pinned && !grabPaused
    signal grabCleared()                // a click outside closed it

    // back to the box, without passing through the hover card; safe to call more than once.
    // Closed under the pointer: stay a box until it leaves and comes back (closed from elsewhere —
    // Esc, a keybind — the next hover opens as usual)
    function reset() { openTimer.stop(); closeTimer.stop(); hoverSuppressed = hovered; hoverOpen = false }
    onPinnedChanged: {
        if (!pinned) { reset(); CardGrab.holderClosed(pop, closedByClick); closedByClick = false; handedOff = false }
        CardGrab.setPinned(pop, pinned);
    }
    // pinned beside the cards open now (opened from one of them): they stay open (elements/CardGrab.qml)
    function pinBeside() { CardGrab.join(pop); pin() }
    // open beside the card you're in without taking its grab (nor the keyboard): you stay there
    function openBeside() { if (CardGrab.add(pop)) handedOff = true; pin() }
    // kept beside another card: its own grab is the other's now; regrab() takes it back
    property bool handedOff: false
    property bool closedByClick: false
    function regrab() { handedOff = false }
    function handOff() { handedOff = true }
    function alone() { CardGrab.alone(pop) }
    Component.onDestruction: CardGrab.forget(pop)

    function hover(h) {
        hovered = h;
        if (h) { closeTimer.stop(); if (hoverOpens && !hoverSuppressed && !open && canOpen) openTimer.restart() }
        else { hoverSuppressed = false; openTimer.stop(); closeTimer.restart() }
    }
    // start opening if the pointer is inside and nothing blocks it (no-op otherwise)
    function requestOpen() { if (hoverOpens && hovered && !hoverSuppressed && !open && canOpen && !openTimer.running) openTimer.start() }
    onCanOpenChanged: if (!canOpen) openTimer.stop(); else requestOpen()
    function pin() { openTimer.stop(); pinned = true }
    // closing a pinned card goes straight back to the box: hover off first, so nothing ever
    // sees it pass through the hover card on the way
    function unpin() { hoverOpen = false; pinned = false }
    function togglePin() { if (pinned) unpin(); else pin(); return pinned }

    Timer { id: openTimer; interval: pop.openDelay; onTriggered: if (pop.canOpen) pop.hoverOpen = true }
    Timer { id: closeTimer; interval: pop.closeDelay; onTriggered: pop.hoverOpen = false }
    HyprlandFocusGrab {
        windows: pop.window?.windows ?? [pop.window]
        active: (pop.pinned || pop.keepGrab) && !pop.grabPaused && !pop.grabHeld && !pop.handedOff
        onCleared: {
            if (pop.grabPaused || pop.grabHeld) return;
            // a card opened beside this one took the grab: this one stays open (CardGrab)
            if (CardGrab.isBeside(pop)) { pop.handedOff = true; return }
            pop.closedByClick = true;
            pop.unpin();
            pop.grabCleared();
        }
    }
}
