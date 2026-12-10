import QtQuick
import Quickshell
import Quickshell.Io

// BarUpdates: tells you when ostrobar itself has an update, and puts it in when you say so.
// About two minutes after the bar starts, then every 12 hours, elements/scripts/barupdate.sh asks the
// git repository the bar was installed from (its folder's upstream) whether there's anything new. Each
// new version is told once, in a notification with Update: a fast-forward to it, then the bar starts
// again. A bar started again without updating tells it again at its first check, in the old one's place
// (that one's buttons ended with the bar that showed it). Nothing on a folder that isn't a git checkout or follows no branch, and nothing by itself on
// one with changes or commits of its own (the notification says to update it by hand).
// Config "checkUpdates": false turns it off. Each check asks the server (GitHub for most): it sees your
// address, as any `git pull` does; nothing else is sent.
// What's new: the notification lists the headlines of the changelog's new entries (or, without any, the
// commits' subjects), and its "What's new" opens them in full (elements/WhatsNew.qml), with Update. After
// the bar's folder moved on (this update, or a git pull by hand), the first start tells what came in the
// same way (only forward, and only when the changelog has something new: a step back or another branch
// says nothing). That reads the folder alone, so it's on with "checkUpdates" false too.
// OSTROBAR_UPDATE_CHECK=<seconds> in the bar's environment: the first check after that long, then that
// often (the tests).
Scope {
    id: root
    readonly property string script: Quickshell.shellPath("elements/scripts/barupdate.sh")
    readonly property string news: Quickshell.shellPath("elements/scripts/whatsnew.py")
    readonly property int every: Number(Quickshell.env("OSTROBAR_UPDATE_CHECK")) || 0
    // the last check: "" (none yet), "none", "failed", "current", "behind" or "changed"
    property string state: ""
    property int count: 0                   // new commits
    property string upstream: ""            // the newest one
    property var subjects: []               // what's new: the changelog's headlines, or the commits' subjects
    property string message: ""             // why a check failed
    property bool loud: false               // this check was asked for: tell its result whatever it is
    property bool toldThisRun: false        // the update waiting was told since the bar started
    // that notification's id, to replace it rather than add one: kept across a reload (the notification
    // server keeps its notifications and ids then), not a restart (a new server numbers from 1 again, and
    // an old id could be another app's notification by then)
    property alias notice: kept.notice
    PersistentProperties {
        id: kept
        reloadableId: "barUpdates"
        property int notice: 0
    }

    StateFile {
        name: "barupdates.json"
        JsonAdapter {
            id: saved
            property string told: ""        // the newest upstream commit told in a notification
            property string seen: ""        // the commit the bar last started on
            property string from: ""        // the one before it, when it moved forward (what's new since)
        }
        onLoaded: head.running = true
        onLoadFailed: head.running = true
    }

    Timer { interval: (root.every || 120) * 1000; running: Config.checkUpdates; onTriggered: root.check(false) }
    Timer { interval: (root.every || 12 * 3600) * 1000; repeat: true; running: Config.checkUpdates; onTriggered: root.check(false) }

    // ── after an update: what came in ──
    Process {
        id: head
        command: ["git", "-C", Quickshell.shellDir, "rev-parse", "HEAD"]
        stdout: StdioCollector {
            onStreamFinished: {
                const now = text.trim();
                if (!now) return;
                if (saved.seen && saved.seen !== now) {
                    updated.from = saved.seen;
                    updated.lines = [];
                    updated.command = ["python3", root.news, saved.seen, now, "--headlines"];
                    updated.running = true;
                }
                saved.seen = now;
            }
        }
    }
    Process {
        id: updated
        property string from: ""
        property var lines: []
        stdout: SplitParser { onRead: line => { if (line.trim()) updated.lines.push(line) } }
        onExited: {
            if (lines.length === 0) return;        // a step back, another branch, nothing for users
            saved.from = from;
            told.command = ["notify-send", "-a", "ostrobar", "-p", "-i", "system-software-update",
                            "-A", "news=" + Language.t("bar.what_s_new"), Language.t("bar.ostrobar_was_updated"), root.bullets(lines)];
            told.running = true;
        }
    }
    Process {
        id: told
        stdout: SplitParser { onRead: line => { if (line.trim() === "news") root.showNews(saved.from, saved.seen, false) } }
    }

    // up to 5 lines as a list, "…" for more
    function bullets(lines) {
        return lines.slice(0, 5).map(s => "• " + s).join("\n") + (lines.length > 5 ? "\n…" : "");
    }

    // ── the "What's new" window: the changelog's entries from one commit to another, in full ──
    // (made only while it shows, from its file's path: see elements/WhatsNew.qml)
    property bool newsShown: false
    property string newsText: ""
    property bool newsOffer: false
    LazyLoader { id: window; active: root.newsShown; source: Quickshell.shellPath("elements/WhatsNew.qml") }
    Binding { when: window.item !== null; target: window.item; property: "title"; value: Language.t("bar.what_s_new_in_ostrobar") }
    Binding { when: window.item !== null; target: window.item; property: "text"; value: root.newsText }
    Binding { when: window.item !== null; target: window.item; property: "offerUpdate"; value: root.newsOffer }
    Connections {
        target: window.item
        ignoreUnknownSignals: true
        function onUpdate() { root.update() }
        function onDismissed() { root.newsShown = false }
    }
    function showNews(from, to, offerUpdate) {
        if (!from || !to || full.running) return;
        full.offer = offerUpdate;
        full.command = ["python3", root.news, from, to];
        full.running = true;
    }
    Process {
        id: full
        property bool offer: false
        stdout: StdioCollector {
            onStreamFinished: {
                root.newsText = text.trim() || Language.t("bar.nothing_new_in_the_changelog_the");
                root.newsOffer = full.offer;
                root.newsShown = true;
            }
        }
    }

    // ── the check ──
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
            root.subjects = lines.slice(1);
            root.tell();
        }
    }

    function tell() {
        const title = Language.t("bar.ostrobar_has_an_update");
        if (state === "behind" || state === "changed") {
            // each new version once a run of the bar, unless asked: told before this run (the bar started
            // or reloaded since), the notification shown has lost its buttons (they were the old run's
            // notify-send), so it's told again (after a reload in that one's place: notice)
            if (!loud && saved.told === upstream && toldThisRun) return;
            saved.told = upstream;
            toldThisRun = true;
            // (the changelog's headlines, or the commits' first lines: in English, as they're written)
            const what = bullets(subjects);
            // with changes of its own: What's new only (updating is for whoever made them)
            const own = state === "changed";
            ask.command = ["notify-send", "-a", "ostrobar", "-p", "-i", "system-software-update"]
                .concat(root.notice > 0 ? ["-r", String(root.notice)] : [])
                .concat(own ? [] : ["-A", "update=" + Language.t("bar.update")])
                .concat(["-A", "news=" + Language.t("bar.what_s_new"), title,
                         own ? what + "\n\n" + Language.t("bar.ostrobar_s_folder_has_changes_of", { shell_dir: Quickshell.shellDir }) : what]);
            ask.running = false;            // (one still waiting: this one takes its place)
            ask.running = true;
        } else if (loud) {
            note(state === "current" ? Language.t("bar.ostrobar_is_up_to_date")
                 : state === "none" ? Language.t("bar.ostrobar_isn_t_updated_through_git")
                 : Language.t("bar.couldn_t_check_for_an_update"),
                 state === "failed" ? message : "");
        }
    }
    function note(title, body) {
        Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "system-software-update", title, body]);
    }
    Process {
        id: ask
        stdout: SplitParser {
            onRead: line => {
                if (/^\d+$/.test(line.trim())) root.notice = Number(line.trim());    // (-p: its id, first)
                else if (line.trim() === "update") root.update();
                else if (line.trim() === "news") root.showNews("HEAD", root.upstream, root.state === "behind");
            }
        }
    }
    // detached: the new files restart the bar, and a restart ends what the bar started (restart.sh)
    function update() {
        Quickshell.execDetached(["sh", script, "pull", "--restart", "--failed", Language.t("bar.ostrobar_s_update_didn_t_go")]);
    }

    IpcHandler {
        target: "barUpdates"
        // check now and tell the result, whatever it is
        function check(): void { root.check(true) }
        // put the update in now (as the notification's Update)
        function update(): void { root.update() }
        // the "What's new" window: the update waiting, if there's one, else the last one that came in
        function news(): void {
            if ((root.state === "behind" || root.state === "changed") && root.upstream)
                root.showNews("HEAD", root.upstream, root.state === "behind");
            else root.showNews(saved.from, saved.seen, false);
        }
        function closeNews(): void { root.newsShown = false }
        function state(): string {
            return JSON.stringify({ state: root.state, count: root.count, upstream: root.upstream,
                                    subjects: root.subjects, message: root.message, told: saved.told,
                                    seen: saved.seen, from: saved.from, newsShown: root.newsShown && window.item !== null,
                                    on: Config.checkUpdates });
        }
    }
}
