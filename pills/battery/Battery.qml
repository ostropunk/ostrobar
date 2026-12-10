pragma Singleton
import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Services.UPower
import qs.elements

// The laptop's battery from UPower, once for every bar: the level, what it's doing, the low warning
// (a notification, once each time it gets there) and the `battery` commands. BatteryPill shows it.
Singleton {
    id: root

    readonly property int warnAt: Config.settingsOf("battery").warnAt ?? 10     // the "warnAt" setting (read here)

    readonly property var dev: UPower.displayDevice              // all the batteries as one
    readonly property var laptop: UPower.devices.values.find(d => d.isLaptopBattery && d.isPresent) ?? null
    readonly property bool present: laptop !== null
    // known only once UPower has answered: before that the level reads 0
    readonly property bool known: present && (dev?.ready ?? false) && (dev?.isPresent ?? false)
    readonly property int pct: {
        const v = dev?.percentage ?? 0;
        return Math.round(v > 1 ? v : v * 100);                    // 0…1 (be tolerant of 0…100 too)
    }
    readonly property int st: dev?.state ?? UPowerDeviceState.Unknown
    readonly property bool charging: st === UPowerDeviceState.Charging || st === UPowerDeviceState.PendingCharge
    readonly property bool full: st === UPowerDeviceState.FullyCharged
    readonly property bool onBattery: UPower.onBattery
    readonly property bool low: known && onBattery && warnAt > 0 && pct <= warnAt

    readonly property string stateText:
        full ? Language.t("battery.full")
        : charging ? Language.t("battery.charging")
        : onBattery ? Language.t("battery.on_battery")
        : Language.t("battery.plugged_in_not_charging")

    // "2 hours 15 minutes", in whole words (a screen reader reads it as it's written)
    function span(seconds) {
        const m = Math.max(1, Math.round(seconds / 60)), h = Math.floor(m / 60), mm = m % 60;
        const hours = Language.t("battery.hours", { count: h });
        const mins = Language.t("battery.minutes", { count: mm });
        return h === 0 ? mins : mm === 0 ? hours : hours + " " + mins;
    }
    readonly property string timeText:
        charging && (dev?.timeToFull ?? 0) > 0 ? Language.t("battery.full_in", { span: span(dev.timeToFull) })
        : onBattery && (dev?.timeToEmpty ?? 0) > 0 ? Language.t("battery.left", { span: span(dev.timeToEmpty) })
        : ""
    // how much it holds now, of what it held new
    readonly property string healthText: laptop?.healthSupported && (laptop?.healthPercentage ?? 0) > 0
        ? Language.t("battery.health", { value: Math.round(laptop.healthPercentage) }) : ""

    property bool warned: false
    onLowChanged: {
        if (!low) { warned = false; return }
        if (warned) return;
        warned = true;
        Quickshell.execDetached(["notify-send", "-a", "ostrobar", "-u", "critical", "-i", "battery-caution",
                                 Language.t("battery.battery_low"), Language.t("battery.left_plug_in_the_charger", { pct: pct })]);
    }

    // the power profile (power-profiles-daemon): asked whether it runs (BatteryPill, when its card opens)
    property bool profilesRun: false
    function checkProfiles() { if (!ppd.running) ppd.running = true }
    Process {
        id: ppd
        command: ["sh", "-c", "command -v powerprofilesctl >/dev/null && powerprofilesctl get >/dev/null"]
        onExited: code => root.profilesRun = code === 0
    }

    IpcHandler {
        target: "battery"
        function get(): string {
            return root.known ? `${root.pct}% · ${root.stateText}` + (root.timeText ? ` · ${root.timeText}` : "") : "no battery";
        }
    }
}
