pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// Pending package updates: scripts/updates.py checks (repos with checkupdates, the AUR with the
// helper) and writes ~/.cache/ostrobar/updates.json; this reads it and follows it. The bar checks
// a minute after it starts (at login), then every `checkEvery` hours (6), each time unless the last
// check is under an hour old, so a restart, a reload or a ↻ just before doesn't check again. A check
// asks your mirror for the package lists and the AUR once: a few times a day is what they expect.
// A check can also come from the card (↻) or ipc.
// Nothing here installs anything: update() opens a terminal that runs the update.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call updates check | update | count
Singleton {
    id: root

    readonly property var settings: Config.settingsOf("updates")     // (read here, not handed over by the pill)
    readonly property string helper: settings.helper || "auto"      // auto, yay, paru, pikaur, none
    readonly property string terminal: settings.terminal ?? ""      // "": the bar's, $TERMINAL
    // hours between checks (at least 1; 0: only at login and when asked)
    readonly property real every: { const h = Number(settings.checkEvery ?? 6); return h > 0 ? Math.max(1, h) : 0 }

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
        proc.command = ["python3", "-I", script, "check", "--helper", helper, "--lang", Language.lang]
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
    // then now and then while it runs (it was once a login: a bar left running never checked again)
    Timer { interval: root.every * 3600000; running: root.every > 0; repeat: true; onTriggered: root.check(false) }

    // a terminal that updates everything (the helper's -Syu, else pacman's), checks again and
    // waits for Enter
    function update() {
        const sh = 'cmd=$(python3 -I "$1" command --helper "$2"); echo "$ $cmd"; $cmd; '
                 + 'python3 -I "$1" check --helper "$2" --lang "$3"; printf "\\n%s " "$4"; read _';
        Quickshell.execDetached(["env"].concat(terminal ? ["TERMINAL=" + terminal] : [],
                                [Quickshell.shellPath("elements/scripts/terminal.sh"), "--class", "ostrobar-updates",
                                 "--title", Language.t("updates.name"), "--", "sh", "-c", sh, "sh", script, helper, Language.lang, Language.t("updates.terminal.done")]));
    }

    IpcHandler {
        target: "updates"
        function check(): void { root.check(true) }
        function update(): void { root.update() }
        function count(): int { return root.count }
    }
}
