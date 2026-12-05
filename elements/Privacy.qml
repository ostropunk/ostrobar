pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// What the bar keeps about you, and forgetting it (⚙ → Privacy → Forget everything). Each pill that
// keeps something about you (a history, what it learned, a cache with your places in it) says so here
// and forgets its own; the ⚙ card lists them and asks them all at once. Your settings, alarms, accounts
// and passwords aren't in it: they're yours, and the setups take them away.
//
//   in a pill's backend (Component.onCompleted):
//       Privacy.keeps("notification", () => text, () => root.clearAll())
//   the ⚙ card:
//       Privacy.list        [{ name, what }], what the pills on the bar keep, the bar's own first
//       Privacy.forgetAll() each one forgets; a notification says it's done
//
// The bar's own (this file): your places (the keyring's, and config.json's "location" and "home": the bar's
// place back to its default), config.json's older copies (they may hold your places as text), the place
// search's cache, the restart log. docs/reference/privacy.md lists it all.
Singleton {
    id: root

    property var keepers: ({})              // name → { what: () → text, forget: () → void }
    property int changes: 0
    function keeps(name, what, forget) { keepers[name] = { what: what, forget: forget }; changes++ }
    function drop(name) { if (name in keepers) { delete keepers[name]; changes++ } }

    readonly property var list: {
        changes; L.lang;
        return [{ name: "bar", what: L.t("your places, config.json's older copies, the place search's cache, the restart log") }]
            .concat(Object.keys(keepers).sort().map(k => ({ name: k, what: keepers[k].what() })));
    }

    function forgetAll() {
        for (const k of Object.keys(keepers)) {
            try { keepers[k].forget() } catch (e) { console.warn(`privacy: ${k} didn't forget: ${e}`) }
        }
        // the bar's own: the files first, then your places (config.json written without them makes the
        // last good copy again, which the deleting mustn't take away)
        const state = (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/ostrobar";
        const cache = (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar";
        files.command = ["sh", "-c", 'rm -f "$1"/config-*.json "$1"/config.last-good.json "$1"/restarts.log; rm -rf "$2"/places',
                         "forget", state, cache];
        files.running = true;
    }
    Process {
        id: files
        onExited: {
            Config.lastGoodText = "";           // (the copy in memory too: "restore" would bring your places back)
            Share.asked = ({});                 // (the questions asked, with their places: leave-by)
            Location.forget();
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", L.t("Forgotten"),
                                     L.t("What the bar kept about you is gone. Your settings, alarms and accounts are as they were.")]);
        }
    }
}
