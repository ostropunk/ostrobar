pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io

// Your config follows what's installed. pacman writes /var/log/pacman.log at every install and
// removal; the bar watches that one file (never reads it: preload off) and, once it has been quiet
// for a while, asks the install helper what changed (commands/install.py --apps --status --tidy; it
// keeps what it has seen in ~/.local/state/ostrobar/apps.json, and the first time takes what's
// there as it is):
//
// - an app installed later that could follow the theme (on in themeApps, installed, new): asked
//   once; several at once make one notification
//     Set up        a terminal runs ./install.sh --apps <them>, which shows each change first
//     Leave it out  themeApps <app>: false in your config (--apps-off): its own colours, not asked again
//     Not now       asked again a day later
//   one notification at a time: an app installed while it waits joins it, and it closes once
//   it's answered some other way (⚙)
// - an app whose program is gone: taken out of your config's themeApps right away (a copy of the
//   config is kept), and said in a quiet notification
// - a pill on the bar that needs a package that's gone: asked
//     Take it off   off the bar, settings and all (--pills-off; a copy of the config is kept)
//     Keep it       not asked again while the same packages are missing (--pills-keep)
// The ⚙ pill shows what waits (apps, pills), with the same choices.
//
// Only what pacman installs is seen (yay and paru use it too): an app from Flatpak, an AppImage
// or a build of your own isn't, and an app counts as installed when its program is on PATH.
//
//   qs -p ~/.config/quickshell/ostrobar ipc call installs check | list | setup "<app> …"
Singleton {
    id: root

    property var apps: []           // [{ app, title, line }] (line: it needs a line in its own config)
    property var pills: []          // [{ pill, packages }]
    readonly property string helper: Quickshell.shellPath("commands/install.py")
    readonly property string terminal: Quickshell.shellPath("elements/scripts/terminal.sh")   // $TERMINAL, else one installed

    FileView {
        path: "/var/log/pacman.log"
        preload: false              // ~1 MB: only that it changed matters (a rotated log is followed too)
        watchChanges: true
        printErrors: false
        onFileChanged: quiet.restart()
    }
    // an upgrade writes hundreds of lines: one check once it's over
    Timer { id: quiet; interval: 10000; onTriggered: root.check() }
    // and once after the bar starts (something installed while it wasn't running), a little later
    Timer { interval: 30000; running: true; onTriggered: root.check() }

    function check() {
        if (!status.running) status.running = true;
    }
    Process {
        id: status
        command: ["python3", root.helper, "--apps", "--status", "--tidy"]   // (not -I: it adds elements/scripts to its imports)
        stdout: StdioCollector {
            onStreamFinished: {
                let d;
                try { d = JSON.parse(text) } catch (e) { return }
                root.apps = d.new ?? [];
                root.pills = d.pills ?? [];
                if ((d.gone ?? []).length)
                    Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-u", "low", "-i", "preferences-desktop-theme",
                                             Language.t("bar.not_installed", { gone: d.gone.join(", ") }),
                                             Language.t("bar.taken_out_of_the_apps_that")]);
                root.offerApps();
                root.offerPills();
            }
        }
        stderr: SplitParser { onRead: line => console.warn("installs:", line) }
    }

    // when each was offered last (ms), so a reload or "Not now" doesn't ask again at once
    StateFile {
        id: asked
        name: "installs.json"
        JsonAdapter { id: seen; property var when: ({}) }
    }
    function due(keys) {
        const day = 24 * 3600 * 1000, now = Date.now();
        const out = keys.filter(k => !(now - (seen.when[k] ?? 0) < day));
        if (out.length) {
            const w = Object.assign({}, seen.when);
            for (const k of out) w[k] = now;
            seen.when = w;
        }
        return out;
    }

    function names(list) { return list.map(a => a.title).join(", ") }
    function pillNames(list) { return list.map(p => Language.pillName(p.pill)).join(", ") }   // as people read them
    function packages(list) {   // (no flatMap in Qt's JavaScript)
        return [...new Set(list.reduce((all, p) => all.concat(p.packages), []))].join(", ");
    }

    // A question is a notification with buttons; notify-send waits for the answer (-p: its id first,
    // then the button). While one waits, what it asks about can change: an app joins (the notification
    // is replaced, -r, with them all), or it's answered another way (⚙) or gone (it's closed).
    function offerApps() {
        offer(askApps, apps.map(a => ({ key: "app:" + a.app, name: a.app, item: a })), list => [
            "-i", "preferences-desktop-theme",
            "-A", "setup=" + Language.t("bar.set_up"), "-A", "off=" + Language.t("bar.leave_it_out"), "-A", "later=" + Language.t("bar.not_now"),
            list.length === 1 ? Language.t("bar.is_installed", { title: list[0].title }) : Language.t("bar.new_apps", { names: names(list) }),
            Language.t("bar.it_can_follow_the_bar_s")]);
    }
    function offerPills() {
        offer(askPills, pills.map(p => ({ key: "pill:" + p.pill + ":" + p.packages.join(","), name: p.pill, item: p })), list => [
            "-i", "dialog-warning",
            "-A", "off=" + Language.t("bar.take_it_off"), "-A", "keep=" + Language.t("bar.keep_it"),
            Language.t("bar.not_installed_any_more", { packages: packages(list) }),
            list.length === 1 ? Language.t("bar.the_pill_needs_it_take_it", { pill: list[0].pill })
                              : Language.t("bar.the_pills_need_them_take_them", { pill_names: pillNames(list) })]);
    }
    // waiting: [{ key, name, item }] all that wait now; the ones the open notification names stay in
    // it, the others join when they're due (not asked within a day)
    function offer(ask, waiting, args) {
        const open = ask.running ? ask.list : [];
        const keys = due(waiting.filter(w => !open.includes(w.name)).map(w => w.key));
        const now = waiting.filter(w => open.includes(w.name) || keys.includes(w.key));
        if (ask.running && now.length === open.length && now.every(w => open.includes(w.name))) return;
        const replace = ask.running ? ask.nid : "";
        ask.running = false;                        // the old wait ends (its notification is replaced or closed)
        ask.nid = "";
        if (!now.length) { if (replace) close(replace); return }
        ask.list = now.map(w => w.name);
        ask.command = ["notify-send", "-a", "ostrobar", "-p"].concat(replace ? ["-r", replace] : [], args(now.map(w => w.item)));
        Qt.callLater(() => ask.running = true);
    }
    function close(id) {
        Quickshell.execDetached(["busctl", "--user", "call", "org.freedesktop.Notifications", "/org/freedesktop/Notifications",
                                 "org.freedesktop.Notifications", "CloseNotification", "u", id]);
    }
    Process {
        id: askApps
        property var list: []
        property string nid: ""                     // the notification's id, once notify-send says it
        stdout: SplitParser {
            onRead: line => {
                const s = line.trim();
                if (!askApps.nid && /^[0-9]+$/.test(s)) { askApps.nid = s; return }
                if (s === "setup") root.setUp(askApps.list);
                else if (s === "off") root.leaveOut(askApps.list);
            }
        }
    }
    Process {
        id: askPills
        property var list: []
        property string nid: ""                     // the notification's id, once notify-send says it
        stdout: SplitParser {
            onRead: line => {
                const s = line.trim();
                if (!askPills.nid && /^[0-9]+$/.test(s)) { askPills.nid = s; return }
                if (s === "off") root.pillsOff(askPills.list);
                else if (s === "keep") root.keepPills(askPills.list);
            }
        }
    }

    // a terminal that runs the install helper for these apps, then waits for Enter; afterwards
    // it's checked again (what was set up is known now)
    function setUp(list) {
        if (!list.length || setup.running) return;
        const sh = 'python3 "$1" --apps "${@:3}"; printf "\\n%s " "$2"; read _';
        // in the bar's language, the helper's text too (elements/scripts/language.py)
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", helper, Language.t("bar.done_press_enter_to_close")].concat(list);
        setup.command = [terminal, "--class", "ostrobar-apps", "--title", Language.t("bar.apps_in_the_theme"), "--"].concat(run);
        setup.running = true;
    }
    // the accessibility aids (⚙ All settings → Accessibility): install.py --access in a terminal, which
    // asks which ones and shows each change first
    function setUpAccess() {
        if (setup.running) return;
        const sh = 'python3 "$1" --access; printf "\\n%s " "$2"; read _';
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", helper, Language.t("bar.done_press_enter_to_close")];
        setup.command = [terminal, "--readable", "--class", "ostrobar-apps", "--title", Language.t("bar.accessibility"), "--"].concat(run);
        setup.running = true;
    }
    // the capture plugin (install.py --capture: built for this Hyprland, its line in hyprland.lua)
    function setUpCapture() {
        if (setup.running) return;
        const sh = 'python3 "$1" --capture; printf "\\n%s " "$2"; read _';
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", helper, Language.t("bar.done_press_enter_to_close")];
        setup.command = [terminal, "--readable", "--class", "ostrobar-apps", "--title", Language.t("bar.captures"), "--"].concat(run);
        setup.running = true;
    }
    // a pill onto the bar (⚙ All settings → Pills → Add): install.py --pills-add in a terminal, which
    // fetches it if this install doesn't hold it, puts it at the end of the row, installs its packages
    // when you say so and runs its set-up; the bar reloads with it (Pillset)
    // place: { bar, monitor, mode } (configtext.add_pill), or none: the main rows
    function addPill(name, row, place) {
        if (setup.running) return;
        const where = ["--row", row, "--bar", place?.bar || "main"].concat(place?.monitor ? ["--monitor", place.monitor] : [], place?.mode ? ["--mode", place.mode] : []);
        const sh = 'python3 "$1" --pills-add "${@:3}"; printf "\\n%s " "$2"; read _';
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", helper, Language.t("bar.done_press_enter_to_close"), name].concat(where);
        setup.command = [terminal, "--readable", "--class", "ostrobar-apps", "--title", Language.t("bar.adding", { name: name }), "--"].concat(run);
        setup.running = true;
    }
    // a pill as background services only (⚙ All settings → More pills → Add only background services): install.py
    // --services-add in a terminal, which fetches it, writes config.json "services", installs its packages
    // when you say so and runs its set-up
    function addService(name) {
        if (setup.running) return;
        const sh = 'python3 "$1" --services-add "${@:3}"; printf "\\n%s " "$2"; read _';
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", helper, Language.t("bar.done_press_enter_to_close"), name];
        setup.command = [terminal, "--readable", "--class", "ostrobar-apps", "--title", Language.t("bar.adding_the_background_services_of", { name: name }), "--"].concat(run);
        setup.running = true;
    }
    signal setUpDone()      // a terminal of setUp / setUpAccess / setUpCapture / removeLoginScreen / addPill / addService closed
    Process { id: setup; onExited: { root.check(); root.setUpDone() } }
    // the login screen back to what it was (ostrobar's SDDM theme out, with sudo, in a terminal), and
    // themeApps "sddm" off
    function removeLoginScreen() {
        if (setup.running) return;
        const sh = 'sudo "$1" --remove && python3 "$2" --apps-off sddm; printf "\\n%s " "$3"; read _';
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", Quickshell.shellPath("theming/apps/sddm/install.sh"),
                     helper, Language.t("bar.done_press_enter_to_close")];
        setup.command = [terminal, "--class", "ostrobar-apps", "--title", Language.t("bar.apps_in_the_theme"), "--"].concat(run);
        setup.running = true;
    }

    // pills a slim install took away at the start (no layout names them: Pillset), and the packages
    // the installer put there only for them: one notification; Remove (a terminal asks first) or Keep
    // (not asked again). Without packages: a quiet word that they went, and how to get them back.
    function offerTidy(removed, packages) {
        const title = removed.length ? Language.t("bar.pills_taken_away", { removed: removed.join(", ") }) : Language.t("bar.packages_no_pill_needs_now");
        const back = Language.t("bar.no_bar_names_them_now_all");
        if (!packages.length) {
            Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-u", "low", "-i", "edit-delete", title, back]);
            return;
        }
        askTidy.list = packages;
        askTidy.command = ["notify-send", "-a", "ostrobar", "-p", "-i", "edit-delete",
            "-A", "remove=" + Language.t("bar.remove"), "-A", "keep=" + Language.t("bar.keep_them"), title,
            (removed.length ? back + " " : "") + Language.t("bar.installed_for_them_needed_by_nothing", { packages: packages.join(", ") })];
        askTidy.running = true;
    }
    Process {
        id: askTidy
        property var list: []
        stdout: SplitParser {
            onRead: line => {
                const s = line.trim();
                if (s === "remove") root.removePackages(askTidy.list);
                else if (s === "keep") root.change(["--packages-keep"].concat(askTidy.list));
            }
        }
    }
    // install.py --packages-remove in a terminal: lists them and asks before pacman removes them
    function removePackages(list) {
        if (!list.length || setup.running) return;
        const sh = 'python3 "$1" --packages-remove "${@:3}"; printf "\\n%s " "$2"; read _';
        const run = ["env", "OSTROBAR_LANG=" + Language.lang, "bash", "-c", sh, "bash", helper, Language.t("bar.done_press_enter_to_close")].concat(list);
        setup.command = [terminal, "--readable", "--class", "ostrobar-apps", "--title", Language.t("bar.packages_no_pill_needs_now"), "--"].concat(run);
        setup.running = true;
    }

    function leaveOut(list) { change(["--apps-off"].concat(list)) }
    function pillsOff(list) { change(["--pills-off"].concat(list)) }
    function keepPills(list) { change(["--pills-keep"].concat(list)) }
    function change(args) {
        if (changer.running) return;
        changer.command = ["python3", helper].concat(args);
        changer.running = true;
    }
    Process {
        id: changer
        stderr: SplitParser { onRead: line => console.warn("installs:", line) }
        onExited: root.check()
    }

    IpcHandler {
        target: "installs"
        function check(): void { root.check() }
        function list(): string { return JSON.stringify({ apps: root.apps, pills: root.pills }) }
        // the terminal for these apps (names as in themeApps, space-separated), as Set up does
        function setup(apps: string): void { root.setUp(apps.split(" ").filter(a => a)) }
    }
}
