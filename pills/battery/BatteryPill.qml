import QtQuick
import Quickshell
import Quickshell.Services.UPower
import qs.elements
import qs.pills.battery

// The laptop's battery (UPower, through Battery.qml), shown only on a computer that has one.
//   pill   : the battery's level as an icon (with a bolt while it charges) and in %
//   hover  : card: the level, charging or not, the time left or until full, the power it draws,
//            the battery's health, and the power profile (power-profiles-daemon, when it runs)
//   click  : pins it open
// Low (warnAt % or less, on battery): a notification, once each time it gets there (Battery.qml).
CardPill {
    id: root
    accessibleName: Language.t("battery.battery")
    accessibleValue: Battery.known ? Battery.pct + " %, " + Battery.stateText : ""
    shown: Battery.present

    // ── settings (BatteryConfig.json) ──
    property int warnAt: 10             // a notification at this level, on battery, 0: none (Battery.qml reads it: Config.settingsOf)

    function levelIcon(p, bolt) {   // the theme's lists: empty, 10 … 90 %, full
        const b = Theme.icon(bolt ? "batteryCharging" : "battery");
        if (!Array.isArray(b) || b.length < 11) return "";
        return p >= 95 ? b[10] : p < 5 ? b[0] : b[Math.max(1, Math.min(9, Math.floor(p / 10)))];
    }
    readonly property color levelColor: Battery.low ? Theme.error : Battery.charging ? Theme.green : Theme.text

    onOpenChanged: if (open) Battery.checkProfiles()
    // (PowerProfiles is touched only once the daemon is known to run: Quickshell starts its service on
    // the first use, with a warning in the log on every computer without power-profiles-daemon)
    readonly property var profiles: !Battery.profilesRun ? [] : [
        { p: PowerProfile.PowerSaver, name: Language.t("battery.power_saver"), icon: Theme.icon("powerSaver") },
        { p: PowerProfile.Balanced, name: Language.t("battery.balanced"), icon: Theme.icon("powerBalanced") },
        { p: PowerProfile.Performance, name: Language.t("battery.performance"), icon: Theme.icon("powerPerformance") }
    ].filter(x => x.p !== PowerProfile.Performance || PowerProfiles.hasPerformanceProfile)

    // ───────── the pill ─────────
    readonly property int pillWidth: pillRow.implicitWidth + Theme.px(20)
    readonly property int cardWidth: Theme.card("S")
    readonly property int cardHeight: (peek ? peek.contentHeight : Theme.px(160)) + Theme.px(42)
    tabInset: Theme.px(10)
    tabWidth: root.pillWidth
    peekWidth: root.cardWidth
    peekHeight: root.cardHeight

    tab: TabRow {
        id: pillRow
        spacing: Theme.space(1)
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: root.levelIcon(Battery.pct, Battery.charging)
            color: root.levelColor
            icon: true
        }
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: Battery.known ? Units.percent(Battery.pct) : "–"
            steadyDigits: true
            color: Battery.low ? Theme.error : Theme.text
        }
    }

    peekView: Component { Item {
        readonly property real contentHeight: content.implicitHeight
        width: root.cardWidth; height: root.cardHeight
        CardHeading { pill: root; text: Language.t("battery.battery") }
        CardList {
            id: content
            x: Theme.px(16); y: Theme.px(34)
            width: root.cardWidth - Theme.px(32)
            spacing: Theme.space(1.5)

            Row {   // the level, large, and what it's doing
                spacing: Theme.space(3)
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.levelIcon(Battery.pct, Battery.charging)
                    color: root.levelColor
                    font.family: Theme.font; font.pixelSize: Theme.px(34)
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    Text {
                        text: Units.percent(Battery.pct)
                        color: Battery.low ? Theme.error : Theme.text
                        font.family: Theme.font; font.pixelSize: Theme.fs("title"); font.bold: true
                    }
                    Text {
                        text: Language.cap(Battery.stateText) + (Battery.timeText ? " · " + Battery.timeText : "")
                        color: Theme.textSoft
                        font.family: Theme.font; font.pixelSize: Theme.fs("small")
                    }
                }
            }

            Text {   // the power it draws (or takes in), and its health
                width: parent.width
                wrapMode: Text.Wrap
                visible: text !== ""
                text: [
                    (Battery.dev?.changeRate ?? 0) > 0.05
                        ? Language.t("battery.watts", { count: Math.round(Battery.dev.changeRate * 10) / 10 }) : "",
                    Battery.healthText
                ].filter(s => s).join(" · ")
                color: Theme.textFaint
                font.family: Theme.font; font.pixelSize: Theme.fs("small")
            }

            Heading { visible: Battery.profilesRun; text: Language.t("battery.power_profile") }
            Row {
                visible: Battery.profilesRun
                spacing: Theme.space(1.5)
                Repeater {
                    model: root.profiles
                    delegate: Chip {
                        required property var modelData
                        text: modelData.icon + "  " + modelData.name
                        accessibleName: modelData.name
                        selected: PowerProfiles.profile === modelData.p
                        onClicked: PowerProfiles.profile = modelData.p
                    }
                }
            }
        }
    } }
}
