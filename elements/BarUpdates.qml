import QtQuick
import Quickshell
import Quickshell.Io

// BarUpdates: tells you when ostrobar itself has an update, and puts it in when you say so.
// About two minutes after the bar starts, then every 12 hours, elements/scripts/barupdate.sh asks the
// git repository the bar was installed from (its folder's upstream) whether there's anything new. Each
// new version is told once, in a notification with Update: a fast-forward to it, then the bar starts
// again. Nothing on a folder that isn't a git checkout or follows no branch, and nothing by itself on
// one with changes or commits of its own (the notification says to update it by hand).
// Config "checkUpdates": false turns it off. Each check asks the server (GitHub for most): it sees your
// address, as any `git pull` does; nothing else is sent.
// OSTROBAR_UPDATE_CHECK=<seconds> in the bar's environment: the first check after that long, then that
// often (the tests).
Scope {
    id: root
    readonly property string script: Quickshell.shellPath("elements/scripts/barupdate.sh")
    readonly property int every: Number(Quickshell.env("OSTROBAR_UPDATE_CHECK")) || 0
    // the last check: "" (none yet), "none", "failed", "current", "behind" or "changed"
    property string state: ""
    property int count: 0                   // new commits
    property string upstream: ""            // the newest one
    property var subjects: []               // their first lines, up to 5
    property string message: ""             // why a check failed
    property bool loud: false               // this check was asked for: tell its result whatever it is

    StateFile { name: "barupdates.json"; JsonAdapter { id: saved; property string told: "" } }

    Timer { interval: (root.every || 120) * 1000; running: Config.checkUpdates; onTriggered: root.check(false) }
    Timer { interval: (root.every || 12 * 3600) * 1000; repeat: true; running: Config.checkUpdates; onTriggered: root.check(false) }

    function check(asked) {
        if (checker.running) return;
        loud = asked;
        checker.lines = [];
        checker.running = true;
    }
    Process {
        id: checker
        property var lines: []
        command: ["sh", root.script, "check"]
        stdout: SplitParser { onRead: line => checker.lines.push(line) }
        onExited: {
            const first = (lines[0] ?? "").split(" ");
            root.state = first[0] || "failed";
            root.message = root.state === "failed" ? first.slice(1).join(" ") : "";
            root.count = Number(first[1]) || 0;
            root.upstream = first[2] ?? "";
            root.subjects = lines.slice(1, 6);
            root.tell();
        }
    }

    function tell() {
        const title = L.t("ostrobar has an update");
        if (state === "behind" || state === "changed") {
            // each new version once, unless asked
            if (!loud && saved.told === upstream) return;
            saved.told = upstream;
            // (the newest 5 commits' first lines, in English as they're written)
            const what = L.t("What's new (%1):", count) + "\n" + subjects.map(s => "• " + s).join("\n");
            if (state === "changed") {
                note(title, what + "\n\n" + L.t("ostrobar's folder has changes of its own, so it isn't updated by itself: git pull in %1", Quickshell.shellDir));
                return;
            }
            ask.command = ["notify-send", "-a", "ostrobar", "-p", "-i", "system-software-update",
                           "-A", "update=" + L.t("Update"), title, what];
            ask.running = true;
        } else if (loud) {
            note(state === "current" ? L.t("ostrobar is up to date")
                 : state === "none" ? L.t("ostrobar isn't updated through git here")
                 : L.t("Couldn't check for an update of ostrobar"),
                 state === "failed" ? message : "");
        }
    }
    function note(title, body) {
        Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "system-software-update", title, body]);
    }
    Process {
        id: ask
        stdout: SplitParser { onRead: line => { if (line.trim() === "update") root.update() } }
    }
    // detached: the new files restart the bar, and a restart ends what the bar started (restart.sh)
    function update() {
        Quickshell.execDetached(["sh", script, "pull", "--restart", "--failed", L.t("ostrobar's update didn't go through")]);
    }

    IpcHandler {
        target: "barUpdates"
        // check now and tell the result, whatever it is
        function check(): void { root.check(true) }
        // put the update in now (as the notification's Update)
        function update(): void { root.update() }
        function state(): string {
            return JSON.stringify({ state: root.state, count: root.count, upstream: root.upstream,
                                    subjects: root.subjects, message: root.message, told: saved.told,
                                    on: Config.checkUpdates });
        }
    }
}
