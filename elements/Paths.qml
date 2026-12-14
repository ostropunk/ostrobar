pragma Singleton
import QtQuick
import Quickshell

// Where the bar keeps its files, as the XDG folders say (their defaults when not set). The one place
// that reads XDG_*_HOME or asks Quickshell for its state folder (tests/qmljs_test.py):
//     Paths.state + "/restarts.log"      ~/.local/state/ostrobar/…   what the bar keeps (config copies, the log)
//     Paths.cache + "/updates.json"      ~/.cache/ostrobar/…         what can be fetched or made again
//     Paths.data + "/wallpapers"         ~/.local/share/ostrobar/…   what you'd miss (pictures downloaded for you)
//     Paths.shellState("alarm-rang")     Quickshell's own state folder for this bar (StateFile's)
//     Paths.config("aerc/accounts.conf") another program's config (~/.config/…)
//     Paths.runtime                      XDG_RUNTIME_DIR (sockets), "" when not set: never /tmp
//                                        instead (another user could put a socket of their own there first)
// (Two state folders for now: Paths.state, which the Python helpers share, and Quickshell's.)
Singleton {
    id: root
    readonly property string home: Quickshell.env("HOME")
    function xdg(name, fallback) { return Quickshell.env(name) || root.home + "/" + fallback }

    readonly property string configHome: xdg("XDG_CONFIG_HOME", ".config")
    readonly property string state: xdg("XDG_STATE_HOME", ".local/state") + "/ostrobar"
    readonly property string cache: xdg("XDG_CACHE_HOME", ".cache") + "/ostrobar"
    readonly property string data: xdg("XDG_DATA_HOME", ".local/share") + "/ostrobar"
    readonly property string runtime: Quickshell.env("XDG_RUNTIME_DIR") || ""
    readonly property string cacheHome: xdg("XDG_CACHE_HOME", ".cache")      // (a program of its own: ~/.cache/<it>)

    function config(rel) { return root.configHome + "/" + rel }
    function shellState(name) { return Quickshell.statePath(name) }
}
