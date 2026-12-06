pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// Pending package updates: scripts/updates.py checks (repos with checkupdates, the AUR with the
// helper) and writes ~/.cache/ostrobar/updates.json; this reads it and follows it. The bar checks
// once a minute after it starts (at login), unless the last check is under an hour old, so a
// restart or a reload doesn't check again. A check can also come from the card (↻) or ipc.
// Nothing here installs anything: update() opens a terminal that runs the update.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call updates check | update | count
Singleton {
    id: root

    readonly property var settings: Config.settingsOf("updates")     // (read here, not handed over by the pill)
    readonly property string helper: settings.helper || "auto"      // auto, yay, paru, pikaur, none
    readonly property string terminal: settings.terminal ?? ""      // "": the bar's, $TERMINAL

    readonly property string script: Quickshell.shellPath("pills/updates/scripts/updates.py")
    readonly property string statePath: (Quickshell.env("XDG_CACHE_HOME") || Quickshell.env("HOME") + "/.cache") + "/ostrobar/updates.json"

    property var repo: []                   // [{ name, from, to }]
    property var aur: []
    property var errors: []
    property real checked: 0                // ms
    property string usedHelper: ""
    readonly property int count: repo.length + aur.length
    readonly property bool checking: proc.running

    FileView {
        id: file
        path: root.statePath
        watchChanges: true
        printErrors: false
        onFileChanged: reload()
        onLoaded: {
            try {
                const d = JSON.parse(text());
                root.repo = d.repo ?? []; root.aur = d.aur ?? []; root.errors = d.errors ?? [];
                root.checked = d.checked ?? 0; root.usedHelper = d.helper ?? "";
            } catch (e) { console.warn("updates:", e) }
        }
    }

    function check(force) {
        if (proc.running) return;
        proc.command = ["python3", "-I", script, "check", "--helper", helper, "--lang", L.lang]
                       .concat(force ? [] : ["--if-older", "3600"]);
        proc.running = true;
    }
    Process {
        id: proc
        stderr: SplitParser { onRead: line => console.warn("updates:", line) }
        onExited: file.reload()         // the watch may miss a replace that came quickly
    }
    // at start (the bar starts at login): a minute later, when the network is surely up
    Timer { interval: 60000; running: true; onTriggered: root.check(false) }

    // a terminal that updates everything (the helper's -Syu, else pacman's), checks again and
    // waits for Enter
    function update() {
        const sh = 'cmd=$(python3 -I "$1" command --helper "$2"); echo "$ $cmd"; $cmd; '
                 + 'python3 -I "$1" check --helper "$2" --lang "$3"; printf "\\n%s " "$4"; read _';
        Quickshell.execDetached(["env"].concat(terminal ? ["TERMINAL=" + terminal] : [],
                                [Quickshell.shellPath("elements/scripts/terminal.sh"), "--class", "ostrobar-updates",
                                 "--title", L.t("Updates"), "--", "sh", "-c", sh, "sh", script, helper, L.lang, L.t("Done · press Enter to close")]));
    }

    IpcHandler {
        target: "updates"
        function check(): void { root.check(true) }
        function update(): void { root.update() }
        function count(): int { return root.count }
    }
}
