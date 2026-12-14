pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import qs.elements

// The screen's and the keyboard's light, through brightnessctl (it asks logind, so no root and no
// group needed). Read when the bar starts, after every change, when a card opens, and every few
// seconds while a brightness pill is seen (something else may change it). The keys go through
// `ipc call brightness up` … so the bar shows the level each time (BrightnessPill's popup).
Singleton {
    id: root

    // the devices: { name, pct } or null. The screen: a backlight (the laptop's own panel, not
    // acpi_video when there's another); the keyboard: a light named …kbd_backlight
    property var screen: null
    property var keyboard: null
    readonly property bool any: screen !== null || keyboard !== null

    // a key changed one of them: "screen" or "keyboard" (the pill on the focused monitor shows it,
    // unless osdShown: the bar couldn't be seen, so it showed on the screen: elements/OnScreenIndicator.qml)
    signal stepped(string which)
    property bool osdShown: false
    // the on-screen indicator: here, not in the pill, so it goes on when the pills go (a mode without
    // a bar). The pill's "osd" setting (false: off), wherever a brightness pill is named
    readonly property bool osd: Config.settingsOf("brightness").osd !== false
    function sunIcon(p) {   // the theme's "brightness": dim, middle, bright
        const b = Theme.icon("brightness");
        if (!Array.isArray(b) || b.length < 3) return "";
        return p < 34 ? b[0] : p < 67 ? b[1] : b[2];
    }
    function showOsd(which) {
        if (!osd) return false;
        const pct = (which === "keyboard" ? keyboard?.pct : screen?.pct) ?? 0;
        return OnScreenIndicator.show(which === "keyboard" ? Theme.icon("keyboardLight") : sunIcon(pct), pct / 100, Units.percent(pct));
    }

    function refresh() { if (!list.running) { listAt = Date.now(); list.running = true } }
    // a read that started before a set had landed (brightnessctl runs apart) gave the old value back:
    // the slider jumped back. Such a read keeps what was set (the next one confirms it)
    property real setAt: 0
    property real listAt: 0
    function fresher(read, shown, stale) {
        return stale && read && shown && read.name === shown.name ? Object.assign({}, read, { pct: shown.pct }) : read;
    }
    Process {
        id: list
        // (without brightnessctl: nothing, quietly; Quickshell warns when a program isn't there)
        command: ["sh", "-c", "command -v brightnessctl >/dev/null && exec brightnessctl -l -m"]
        running: true
        stdout: StdioCollector {
            onStreamFinished: {
                // name,class,current,percent,max   (e.g. intel_backlight,backlight,9600,50%,19200)
                const rows = text.split("\n").map(l => l.split(",")).filter(c => c.length >= 5)
                    .map(c => ({ name: c[0], kind: c[1], pct: parseInt(c[3]) || 0, max: parseInt(c[4]) || 0 }));
                const lights = rows.filter(r => r.kind === "backlight");
                const stale = root.listAt < root.setAt + 500;
                root.screen = root.fresher(lights.find(r => !r.name.startsWith("acpi_video")) ?? lights[0] ?? null, root.screen, stale);
                root.keyboard = root.fresher(rows.find(r => r.kind === "leds" && r.name.includes("kbd_backlight")) ?? null, root.keyboard, stale);
                if (root.screen) root.offer();
                if (root.screen && root.waiting) { const w = root.waiting; root.waiting = null; root.take(w.id, w.pct) }
            }
        }
    }
    Timer {     // while a pill is seen: something else may have changed it
        interval: 5000; repeat: true; running: Seen.any("brightness")
        onTriggered: root.refresh()
    }

    // set one to pct (0–100). The screen never goes below 1 %: black, it looks off
    function set(which, pct) {
        const d = which === "keyboard" ? keyboard : screen;
        if (!d) return;
        const v = Math.max(which === "keyboard" ? 0 : 1, Math.min(100, Math.round(pct)));
        const now = Object.assign({}, d, { pct: v });     // shown at once; the next read confirms it
        if (which === "keyboard") keyboard = now; else screen = now;
        setAt = Date.now();
        Quickshell.execDetached(["brightnessctl", "-q", "-d", d.name, "set", v + "%"]);
    }
    // a step up (dir 1) or down (-1): 5 % for the screen (1 % at the bottom, where it shows most),
    // the keyboard's own steps when it has few (a Mac's has many: then 10 %)
    function step(which, dir) {
        const d = which === "keyboard" ? keyboard : screen;
        if (!d) return;
        let by = which === "keyboard" ? (d.max > 0 && d.max <= 10 ? 100 / d.max : 10)
                                      : (d.pct + dir <= 5 ? 1 : 5);
        set(which, d.pct + dir * by);
        osdShown = showOsd(which);
        stepped(which);
    }

    // ── the automations' "set": { "brightness": 40 } (Share type "brightness"): set while the automation's time lasts,
    // back to what it was when it's withdrawn (the automations withdraw one before sending the next). What it
    // was is kept in a ledger, so it comes back after a restart too ──
    readonly property var ledger: Share.ledger("brightness-share.json")
    property var waiting: null          // { id, pct } until the screen is known
    function take(id, pct) {
        if (!screen) { waiting = { id: id, pct: pct }; return }
        if (!ledger.find(id)) ledger.remember(id, String(screen.pct));
        set("screen", pct);
    }
    // offered once a screen light is found: without one there's nothing to set, and nobody is told
    // there is (the automations' status says nothing of it)
    property bool offered: false
    function offer() {
        if (offered) return;
        offered = true;
        Share.accept("brightness.screen", { types: ["brightness"], label: () => Language.t("brightness.brightness"), icon: "monitor",
            receive: p => {
                const pct = parseInt(p.data);
                if (!(pct >= 1 && pct <= 100)) return null;
                root.take(p.id, pct);
                return Units.percent(pct);
            },
            withdraw: id => {
                if (root.waiting?.id === id) root.waiting = null;
                const before = parseInt(root.ledger.find(id));
                root.ledger.forget(id);
                if (before >= 1) root.set("screen", before);
            } });
    }

    IpcHandler {
        target: "brightness"
        function up(): void { root.step("screen", 1) }
        function down(): void { root.step("screen", -1) }
        function keyboardUp(): void { root.step("keyboard", 1) }
        function keyboardDown(): void { root.step("keyboard", -1) }
        function set(pct: int): void { root.set("screen", pct); root.osdShown = root.showOsd("screen"); root.stepped("screen") }
        function get(): string {
            return (root.screen ? `screen ${root.screen.pct}%` : "no screen light")
                 + (root.keyboard ? ` · keyboard ${root.keyboard.pct}%` : "");
        }
    }
}
