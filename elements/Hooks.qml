pragma Singleton
import QtQuick
import Quickshell

// Hooks: what the bar's own parts (elements/Rules.qml) use of a pill, by name; if the pill that offers
// it isn't on the bar, the call does nothing and gives `undefined`. Pills don't use each other through
// hooks: they go through Share (elements/Share.qml: send, ask), where nothing names another pill.
// What stays here waits on a decision about the bar's services (rules, and what a pill does for the
// bar when it isn't on it): don't add to it.
//
//   offer (in a backend's Component.onCompleted):
//       Hooks.provide("notifs.setDnd", on => root.setDnd(on))
//   use (elements/ only):
//       if (Hooks.has("notifs.setDnd")) Hooks.call("notifs.setDnd", true)
//   tell the users that what a hook answers has changed (bindings that call hooks re-run):
//       Hooks.changed()           and in a binding:  { Hooks.changes; return Hooks.call(…) }
//
// The hooks there are (docs/reference/framework.md, "Hooks", has them too):
//   notifs.setDnd(on)                                    notification: do not disturb on or off (the rules)
//   weather.condition() → word                           weather: the weather now as a rule's word
Singleton {
    id: root

    property var handlers: ({})             // name → function; filled in place
    property int changes: 0                 // bumped when hooks come or go, or say they've changed

    function provide(name, fn) { handlers[name] = fn; changes++ }
    function has(name) { changes; return handlers[name] !== undefined }
    function call(name, ...args) {
        const fn = handlers[name];
        return fn ? fn(...args) : undefined;
    }
    function changed() { changes++ }
}
