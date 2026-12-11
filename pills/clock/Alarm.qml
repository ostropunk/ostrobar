pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements
import qs.pills.clock

// Alarms for the clock widget: any number of them, each once or every day.
// Saved in Quickshell's state dir (not in the dotfiles), so they survive restarts.
//
// An alarm: { id, hour, minute, daily, enabled, ringAt (ms), snoozeUntil (ms), label? }
// Other pills set alarms through Share ("clock.alarm" takes an event); the ids they sent are kept in
// clock-share.json (Share.ledger): the same id again moves that alarm instead of making another.
// Ringing also tells whoever takes a "notification" (the phone pill), unless the pill's
// "ringElsewhere" is false.
// Each pending alarm has a systemd user timer (see "going off" below): alarms ring even with
// the bar down (`systemctl --user list-timers 'ostrobar-alarm-*'`).
// When one rings, Ringer pauses music and opens the clock panel (close / snooze, 60 s timeout).
Singleton {
    id: root

    // writes wait for the next turn: changes in a row on a file not read yet (a first start) made
    // each write read the one before back in, and the last change was lost
    StateFile {
        id: file
        name: "alarms.json"
        // no watchChanges: only this bar writes the file (reloading on our own
        // writes raced with multi-step updates)
        onLoaded: root.offerShare()
        onLoadFailed: root.offerShare()
        JsonAdapter {
            id: data
            property var alarms: []
        }
    }

    readonly property var alarms: data.alarms ?? []
    onAlarmsChanged: {
        Share.changed();                    // what clock.alarm's state() answers may have changed
        if (listRead) syncTimers.restart()  // the systemd timers follow
    }

    // qs -p ~/.config/quickshell/ostrobar ipc call clock timer|alarms: the clock panel on that tab
    signal openRequested(string tab)    // "timer" or "alarms"
    IpcHandler {
        target: "clock"
        function timer(): void { root.openRequested("timer") }
        function alarms(): void { root.openRequested("alarms") }
    }

    // ───────── for other pills: Share (elements/Share.qml) ─────────
    // offered once alarms.json is read: before that, state() would say "gone" for every alarm, and
    // departures would throw its reminders away at startup. An event (text/calendar) becomes a one-off
    // alarm at its reminder (its VALARM; none: its start), labelled with its title.
    readonly property var ledger: Share.ledger("clock-share.json")
    readonly property bool ringElsewhere: Config.settingsOf("clock").ringElsewhere !== false    // the clock's setting (read here: the same without the pill)
    function offerShare() {
        Share.accept("clock.alarm", { types: ["text/calendar"], label: () => Language.t("clock.alarm"), icon: "alarmClock",
            receive: p => root.receiveEvent(p), state: id => root.shareState(id), withdraw: id => root.shareWithdraw(id) });
        dropPassed();
        listRead = true;
        syncTimers.restart();
    }
    property var ringingAlarm: null
    readonly property bool ringing: ringingAlarm !== null
    property real now: Date.now()

    // ───────── helpers ─────────
    // "HH:MM": the alarm's key (ipc alarm remove), whatever the clock format
    function timeText(a) { return Language.pad(a.hour) + ":" + Language.pad(a.minute) }
    // as people read it: config.json's "dateTime" clock, or a pill's own (`o`)
    function shownTime(a, o) { return DateTime.time(new Date(2000, 0, 1, a.hour, a.minute).getTime(), o) }
    function nextOccurrence(h, m) {
        const t = new Date();
        const d = new Date(t.getFullYear(), t.getMonth(), t.getDate(), h, m, 0, 0);
        if (d.getTime() <= Date.now()) d.setDate(d.getDate() + 1);
        return d.getTime();
    }
    function dueOf(a) { return a.snoozeUntil > 0 ? a.snoozeUntil : a.enabled ? a.ringAt : 0 }
    // the alarm that rings next (for the pill)
    readonly property var next: {
        now;
        let best = null;
        for (const a of alarms) {
            const d = dueOf(a);
            if (d > 0 && (!best || d < dueOf(best))) best = a;
        }
        return best;
    }
    function untilText(ms) {
        ms -= now;
        if (ms <= 0) return Language.t("clock.now");
        const mins = Math.ceil(ms / 60000), h = Math.floor(mins / 60), m = mins % 60;
        return h > 0 ? `${h} h ${m} min` : `${m} min`;
    }
    // "every day", "tomorrow", "today", "snoozed until 07:35", "off"
    // how many calendar days from now's day to ms's (0 today, 1 tomorrow), by the local dates
    function daysAhead(ms, now) {
        const d = new Date(ms), n = new Date(now);
        return Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - new Date(n.getFullYear(), n.getMonth(), n.getDate())) / 86400000);
    }
    function describe(a) {
        if (a.snoozeUntil > 0) return Language.t("clock.snoozed_until", { time: DateTime.time(a.snoozeUntil) });
        if (!a.enabled) return a.daily ? Language.t("clock.every_day_off") : Language.t("clock.off");
        const ahead = daysAhead(a.ringAt, Date.now());
        // (an alarm from a calendar event can be days ahead: its date then, not "tomorrow")
        const day = ahead === 0 ? Language.t("clock.today") : ahead === 1 ? Language.t("clock.tomorrow")
                  : DateTime.date(new Date(a.ringAt), null, true);
        return (a.daily ? Language.t("clock.every_day") : day) + " · " + Language.t("clock.in", { until_text: untilText(a.ringAt) });
    }

    function save(list) {
        data.alarms = list.slice().sort((x, y) => (x.hour * 60 + x.minute) - (y.hour * 60 + y.minute));
    }
    function update(id, fn) { save(alarms.map(a => a.id === id ? fn(Object.assign({}, a)) : a)) }

    // ───────── actions ─────────
    // the alarm that adding (h, m, daily, label, at) would make again: the same time without a label,
    // or a one-off with the same label at the very same moment (an event sent twice: tests/alarm_test.js)
    function sameAlarm(a, h, m, daily, label, at) {
        if (a.hour !== h || a.minute !== m) return false;
        if (!label) return !a.label;
        return !!at && !daily && !a.daily && a.label === label && a.ringAt === at;
    }
    // label: optional text (e.g. "Resa till Slussen 07:54"); at: exact time in ms (e.g. tomorrow
    // morning for a trip) instead of the next occurrence of h:m. Returns the alarm's id.
    function add(h, m, daily, label, at) {
        // the same alarm already in the list (sameAlarm) → just switch that one on
        const existing = alarms.find(a => sameAlarm(a, h, m, daily, label, at));
        if (existing) {
            update(existing.id, a => { a.enabled = true; a.daily = daily; a.ringAt = at && at > Date.now() ? at : nextOccurrence(h, m); a.snoozeUntil = 0; return a });
            return existing.id;
        }
        const id = Date.now().toString(36) + Math.floor(Math.random() * 1e6).toString(36);
        save(alarms.concat([{
            id: id, hour: h, minute: m, daily: daily, enabled: true,
            ringAt: at && at > Date.now() ? at : nextOccurrence(h, m), snoozeUntil: 0,
            label: label ?? ""
        }]));
        return id;
    }
    function exists(id) { return alarms.some(a => a.id === id && (a.enabled || a.snoozeUntil > 0)) }
    function title(a) { return a.label ? a.label : shownTime(a) }
    // a parcel's id → its alarm's id (receipts from before the ids: the alarm's own id)
    function alarmOf(id) { return ledger.find(id) || id }
    function shareState(id) {
        if (!listRead || !ledger.ready) return undefined;
        const a = alarms.find(x => x.id === alarmOf(id));
        return !a ? "gone" : a.enabled || a.snoozeUntil > 0 ? "active" : "done";
    }
    function shareWithdraw(id) { remove(alarmOf(id)); ledger.forget(id) }
    function receiveEvent(p) {
        const e = Share.readEvent(p.data);
        const at = e && !e.allDay ? e.start - Math.max(0, e.alarm ?? 0) * 60000 : 0;
        if (at <= Date.now()) {
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "alarm-symbolic", Language.t("clock.no_alarm_set"),
                Share.plain(!e ? Language.t("clock.this_isn_t_an_event")
                            : e.allDay ? Language.t("clock.a_whole_day_has_no_time", { title: e.title })
                            : Language.t("clock.that_time_has_passed", { title: e.title }))]);
            return null;
        }
        const d = new Date(at), label = e.title || Language.t("clock.alarm");
        // the same id again (sent twice, or the thing moved): that alarm moves, no second one
        const mine = alarms.find(x => x.id === ledger.find(p.id));
        if (mine) update(mine.id, a => { a.hour = d.getHours(); a.minute = d.getMinutes(); a.daily = false; a.label = label;
                                          a.enabled = true; a.ringAt = at; a.snoozeUntil = 0; return a });
        else ledger.remember(p.id, add(d.getHours(), d.getMinutes(), false, label, at));
        return Language.t("clock.alarm_2", { time: DateTime.time(at) });
    }
    function remove(id) {
        if (ringingAlarm && ringingAlarm.id === id) stop();
        for (const k of ledger.idsOf(id)) ledger.forget(k);
        save(alarms.filter(a => a.id !== id));
    }
    function toggle(id) {
        update(id, a => {
            a.enabled = !a.enabled; a.snoozeUntil = 0;
            a.ringAt = a.enabled ? nextOccurrence(a.hour, a.minute) : 0;
            return a;
        });
    }
    function setDaily(id, daily) { update(id, a => { a.daily = daily; return a }) }

    // At start (a reboot, or the bar was down): alarms whose time passed meanwhile aren't rung late
    // or given a timer again. Once-only ones are deleted (their calendar event stays: it happened),
    // daily ones move on to their next time; one notification names them.
    function dropPassed() {
        const t = Date.now();
        const passed = alarms.filter(a => dueOf(a) > 0 && dueOf(a) < t);
        if (passed.length === 0) return;
        save(alarms.filter(a => !(passed.includes(a) && !a.daily)).map(a => {
            if (!passed.includes(a)) return a;
            const x = Object.assign({}, a);
            x.snoozeUntil = 0;
            x.ringAt = x.enabled ? nextOccurrence(x.hour, x.minute) : 0;
            return x;
        }));
        rangFile.setText("");
        Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "alarm-symbolic", Language.t("clock.missed_alarm"),
                                 passed.map(a => shownTime(a) + (a.label ? " · " + a.label : "")).join(", ") + " " + Language.t("clock.the_computer_was_off")]);
    }

    // ───────── going off ─────────
    // systemd rings the alarms: scripts/alarm-timers.sh keeps one user timer per pending alarm,
    // and when one goes off, scripts/alarm-fire.sh asks the bar (ipc alarm fire <id> <due>). With
    // the bar down or hung it rings by itself and notes that in alarm-rang. After suspend, systemd
    // fires the timers that passed as soon as the computer wakes.
    function dueS(a) { return Math.ceil(dueOf(a) / 1000) }
    function goOff(a, rangAlready) {
        const late = Date.now() - dueOf(a);
        // after ringing: daily → tomorrow; once → stays in the list, switched off
        update(a.id, x => {
            x.snoozeUntil = 0;
            if (x.daily && x.enabled) x.ringAt = nextOccurrence(x.hour, x.minute);
            else { x.enabled = false; x.ringAt = 0 }
            return x;
        });
        if (rangAlready) return;
        if (late < 10 * 60000) ring(a);
        else Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-i", "alarm-symbolic",
                                      Language.t("clock.missed_alarm"), shownTime(a) + (a.label ? " · " + a.label : "") + " " + Language.t("clock.the_computer_was_asleep")]);
    }
    // from the timer; a stale one (moved, removed) or one while another rings is left to the check below
    function fire(id, due) {
        const a = alarms.find(x => x.id === id);
        if (a && !ringing && dueS(a) === Number(due)) goOff(a, false);
        return "ok";
    }

    // The safety net: an alarm still due 90 s after its time (and 90 s after the bar started or
    // the computer woke) had no timer, rang while another one did, or rang while the bar was down.
    property real lastTick: 0
    property real awakeSince: 0
    Timer {
        interval: 1000; repeat: true; triggeredOnStart: true
        running: root.alarms.length > 0
        onTriggered: {
            root.now = Date.now();
            if (root.now - root.lastTick > 5000) root.awakeSince = root.now;
            root.lastTick = root.now;
            if (root.ringing || root.now - root.awakeSince < 90000) return;
            const a = root.alarms.find(x => root.dueOf(x) > 0 && root.now - root.dueOf(x) > 90000);
            if (!a) return;
            rangFile.reload();
            rangFile.waitForJob();
            const key = a.id + " " + root.dueS(a);
            const lines = rangFile.text().split("\n").filter(l => l.trim() !== "");
            const rang = lines.includes(key);
            if (rang) rangFile.setText(lines.filter(l => l !== key).map(l => l + "\n").join(""));
            else console.warn("Alarm: no timer rang", key, "- ringing it from the bar");
            root.goOff(a, rang);
        }
    }
    FileView {
        id: rangFile
        path: Quickshell.statePath("alarm-rang")
        printErrors: false
        atomicWrites: false
    }

    // keep the systemd timers in step with the list (after a change settles)
    property bool listRead: false
    Timer {
        id: syncTimers
        interval: 300
        onTriggered: {
            if (timers.running) { restart(); return }
            let args = ["sh", Quickshell.shellPath("pills/clock/scripts/alarm-timers.sh"), Quickshell.shellDir, rangFile.path];
            for (const a of root.alarms)
                if (root.dueOf(a) > 0)
                    args = args.concat([a.id, String(root.dueS(a)), Language.t("clock.alarm_2", { time: root.shownTime(a) }) + (a.label ? " · " + a.label : "")]);
            timers.command = args;
            timers.running = true;
        }
    }
    Process {
        id: timers
        stderr: SplitParser { onRead: line => console.warn("alarm-timers:", line) }
    }

    // ───────── ringing ─────────
    property string notifId: ""
    function ring(a) {
        ringingAlarm = a;
        notifId = "";
        notif.command = ["notify-send", "-p", "-u", "critical", "-a", "ostrobar", "-i", "alarm-symbolic",
                         "-A", "snooze=" + Language.t("clock.snooze_5_min"), "-A", "stop=" + Language.t("clock.stop"), Language.t("clock.alarm_2", { time: shownTime(a) }), a.label || timeText(a)];
        sound.running = true;
        notif.running = true;
        // and elsewhere: whoever takes a notification (the phone pill); none on the bar: nothing
        if (ringElsewhere) {
            const text = "\u23f0 " + Language.t("clock.alarm_2", { time: shownTime(a) }) + (a.label ? " · " + a.label : "");
            for (const t of Share.targets("notification"))
                Share.send({ type: "notification", data: text, label: Language.t("clock.alarm_2", { time: shownTime(a) }), from: "clock", key: a.id + "@" + a.ringAt }, t.id);
        }
        Ringer.start("alarm");      // pauses music, opens the panel, 60 s timeout
    }
    function stop() {
        if (!ringing) return;
        ringingAlarm = null;
        sound.running = false;
        if (notifId !== "")
            Quickshell.execDetached(["gdbus", "call", "--session", "--dest", "org.freedesktop.Notifications",
                                     "--object-path", "/org/freedesktop/Notifications",
                                     "--method", "org.freedesktop.Notifications.CloseNotification", notifId]);
        notif.running = false;
        notifId = "";
    }
    function snooze() {
        if (!ringing) return;
        const id = ringingAlarm.id;
        stop();
        update(id, a => { a.snoozeUntil = Date.now() + 5 * 60000; return a });
    }

    Process {   // alarm sound, about a minute
        id: sound
        // pw-play runs in the background so stopping the loop (SIGTERM) also cuts the clip that's playing
        command: ["sh", "-c", "trap 'kill $p 2>/dev/null; exit 0' TERM; for i in $(seq 40); do pw-play /usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga & p=$!; wait $p || sleep 1.5; done"]
    }
    Process {   // notification with Snooze / Stop; prints its id, then the clicked action
        id: notif
        stdout: SplitParser {
            onRead: line => {
                line = line.trim();
                if (/^\d+$/.test(line) && root.notifId === "") root.notifId = line;
                else if (line === "snooze") Ringer.restart();     // = restart, resumes music
                else if (line === "stop") Ringer.confirm();       // = close, resumes music
            }
        }
        onExited: { if (root.ringing && root.notifId !== "") Ringer.confirm() }   // dismissed = closed
    }

    // qs -p ~/.config/quickshell/ostrobar ipc call alarm add 07:30
    IpcHandler {
        target: "alarm"
        function add(time: string): void {
            const m = /^(\d{1,2}):(\d{2})$/.exec(time.trim());
            if (m) root.add(Number(m[1]) % 24, Number(m[2]) % 60, false);
        }
        function remove(time: string): void {
            const a = root.alarms.find(x => root.timeText(x) === time.trim().padStart(5, "0"));
            if (a) root.remove(a.id);
        }
        // from an alarm's systemd timer (scripts/alarm-fire.sh); "ok" = the bar takes it
        function fire(id: string, due: string): string { return root.fire(id, due) }
        function stop(): void { Ringer.confirm() }
        function snooze(): void { Ringer.restart() }
    }
}
