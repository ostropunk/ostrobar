pragma Singleton
import QtQuick
import Quickshell

// Hooks: how pills use each other without depending on each other. A pill offers something under a
// name, another one calls it by that name; if the pill that offers it isn't on the bar, the call
// does nothing and gives `undefined`. No imports between pill folders needed.
//
//   offer (usually in a backend's Component.onCompleted):
//       Hooks.provide("alarm.add", (hour, minute, daily, label, at) => root.add(hour, minute, daily, label, at))
//   use:
//       const id = Hooks.call("alarm.add", 7, 30, false, "Train");        // undefined: no clock pill
//       if (Hooks.has("alarm.exists")) …
//   tell the users that what a hook answers has changed (bindings that call hooks re-run):
//       Hooks.changed()           and in a binding:  { Hooks.changes; return Hooks.call(…) }
//
// The hooks there are (keep this list up to date; docs/reference/framework.md, "Hooks", has it too):
//   alarm.add(hour, minute, daily, label?, at?) → id      clock: a new alarm (at: exact time in ms)
//   alarm.exists(id) → bool                              clock: still set (on, or snoozed)
//   alarm.remove(id)                                     clock
//   alarm.attachEvent(id, uid)                           clock: a calendar event that goes with the
//                                                        alarm (deleted with it, via calendar.deleteEvent)
//   calendar.addEvent({ calendar, title, date, start?, end?, alarm? }, done?(uid))
//                                                        calendar: start/end "HH:MM" (none: all day),
//                                                        alarm: a reminder that many minutes before
//   calendar.deleteEvent(uid)                            calendar
//   notifs.setDnd(on)                                    notification: do not disturb on or off (the rules)
//   phone.ping(text)                                     phone: a notification on the phone (the alarm's)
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
