import QtQuick
import Quickshell
import Quickshell.Hyprland
import qs.elements

// Signal: a button pill for any PillBox. Click = show/hide special:signal (starts Signal if
// it isn't running; a window rule puts it there). Highlighted while it's shown on this monitor,
// with the unread count from Signal's window title.
ButtonPill {
    id: root
    accessibleName: Language.t("signal.signal")      // for screen readers
    readonly property var signalWin: Hyprland.toplevels.values.find(t => (t.wayland?.appId ?? t.lastIpcObject?.class ?? "") === "signal") ?? null
    readonly property int unread: parseInt(((signalWin?.title ?? "").match(/\((\d+)\)/) ?? [])[1] ?? "0")
    // (not "shown": that's the framework's "in the box at all")
    readonly property bool onScreen: SpecialWorkspaces.activeSpecial[box?.window?.screen?.name ?? ""] === "special:signal"

    active: onScreen
    icon: Theme.icon("signal")
    iconColor: signalWin ? Theme.blue : Theme.textFaint
    count: unread
    // Signal's own notifications: the count here shows them, so the bell leaves them out while this pill
    // is on a bar (an extra: config "extras": { "signal.notices": true }). Signal Desktop's: desktop entry
    // or app name "signal"; and the phone's Signal through KDE Connect (its title "Signal", the sender in
    // the text): the same messages reach Signal Desktop, a linked device, and its count
    Component.onCompleted: Share.accept("signal.notices", { types: [], label: () => Language.t("signal.signal"), icon: "signal", view: true,
                                                            claims: note => /^signal(-desktop)?$/i.test(note.entry) || /^signal$/i.test(note.app)
                                                                            || (/kdeconnect/i.test(note.entry) && /^signal$/i.test(note.summary)) })
    onClicked: {
        box?.closeAll();
        if (!signalWin) Quickshell.execDetached(["signal-desktop"]);
        Hyprland.dispatch('hl.dsp.workspace.toggle_special("signal")');
    }
}
