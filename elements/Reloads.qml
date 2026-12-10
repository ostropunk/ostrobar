import QtQuick
import Quickshell
import Quickshell.Io

// Reloads: what a change on disk does to the running bar (shell.qml has one). With config "reload":
// "restart" (the default) the bar starts again a moment later (elements/scripts/restart.sh --after 1.5,
// one restart for a burst); with "hot", Quickshell reloads it in place.
//
// Two ways a change is seen:
//  - Quickshell's reload: it watches the files it loaded and reloads when one is written in place.
//  - the checkout's commit, for developers (config "watchCommits": true, off by default): git writes the
//    files a merge changes as new files, which Quickshell's watcher can miss (a merge of pill files only,
//    2026-12-03). The commit is read every 5 s (.git/HEAD and its branch, two small files; a worktree's
//    .git file and packed-refs too); a new one restarts the bar (in "restart" mode only).
//
// Quickshell's own reload popup never shows: it runs as a second engine generation, and while there are
// two, `ipc` answers "Not ready to accept queries yet". It goes when its fade-out ends, and the fade runs
// only while its window gets frames: under the bar (an open panel over its corner) it can wait for good,
// and the bar's IPC with it (2026-12-02). A failed reload is told in a notification of the bar's instead.
Scope {
    id: root

    // reason: for the bar's start and restart log (elements/scripts/barlog.sh,
    // ~/.local/state/ostrobar/restarts.log), which also tells a bar that ended with no restart (a crash)
    function restart(reason) {
        Quickshell.execDetached(["sh", Quickshell.shellPath("elements/scripts/restart.sh"), "--after", "1.5",
                                 "--reason", reason]);
    }
    // every start (and a hot reload: a second start of the same process), while config "logRestarts" is
    // on. Off, nothing runs; only a mark left from when it was on (restart.sh can't read the config:
    // barlog.sh keeps restarts.on while logging is on) is taken away, which logs "off" once
    function barlog(event) {
        Quickshell.execDetached(["sh", Quickshell.shellPath("elements/scripts/barlog.sh"), event, String(Quickshell.processId)]);
    }
    Component.onCompleted: if (Config.logRestarts) barlog("start")
    Connections {
        target: Config
        function onLogRestartsChanged() { if (Config.logRestarts) root.barlog("start"); else mark.reload() }
    }
    FileView {
        id: mark
        path: (Quickshell.env("XDG_STATE_HOME") || Quickshell.env("HOME") + "/.local/state") + "/ostrobar/restarts.on"
        printErrors: false
        onLoaded: if (!Config.logRestarts) root.barlog("off")
    }

    Connections {
        target: Quickshell
        function onReloadCompleted() {
            Quickshell.inhibitReloadPopup();
            if (Config.reload === "restart") root.restart("files changed (Quickshell reloaded them)");
        }
        property string lastFail: ""
        property real lastFailAt: 0
        function onReloadFailed(error) {
            Quickshell.inhibitReloadPopup();
            // (the bar keeps running as it was; a restart would load the broken file. One write can make
            // Quickshell try twice: the same error again within 10 s isn't told again)
            if (String(error) === lastFail && Date.now() - lastFailAt < 10000) return;
            lastFail = String(error); lastFailAt = Date.now();
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-u", "critical", Language.t("bar.the_bar_s_change_didn_t"),
                                     String(error).split("\n").slice(0, 6).join("\n")]);
        }
    }

    // ── the checkout's commit ──
    property string commit: ""              // the one the bar started on ("" until read, or not a checkout)
    FileView { id: reader; blockLoading: true; printErrors: false }
    function read(path) {
        reader.path = "";
        reader.path = path;
        return String(reader.text() ?? "").trim();
    }
    function absolute(base, p) { return p.startsWith("/") ? p : base + "/" + p }
    // the commit the folder is on, or "" (no git, or a state git is in the middle of writing)
    function current() {
        const top = Quickshell.shellDir;
        const dotgit = read(top + "/.git");                          // a worktree's: "gitdir: …"; a folder reads ""
        const gitDir = dotgit.startsWith("gitdir: ") ? absolute(top, dotgit.slice(8).trim()) : top + "/.git";
        const common = read(gitDir + "/commondir");
        const commonDir = common ? absolute(gitDir, common) : gitDir;
        const head = read(gitDir + "/HEAD");
        if (!head.startsWith("ref: ")) return /^[0-9a-f]{40,64}$/.test(head) ? head : "";
        const ref = head.slice(5).trim();
        const loose = read(commonDir + "/" + ref) || read(gitDir + "/" + ref);
        if (/^[0-9a-f]{40,64}$/.test(loose)) return loose;
        const packed = read(commonDir + "/packed-refs").split("\n").find(l => l.endsWith(" " + ref));
        return packed ? packed.split(" ")[0] : "";
    }
    Timer {
        interval: 5000; repeat: true; running: Config.watchCommits && Config.reload === "restart"; triggeredOnStart: true
        onTriggered: {
            const now = root.current();
            if (!now) return;
            if (!root.commit) { root.commit = now; return }
            if (now === root.commit) return;
            root.restart("new commit " + root.commit.slice(0, 7) + " → " + now.slice(0, 7));
            root.commit = now;
        }
    }
}
