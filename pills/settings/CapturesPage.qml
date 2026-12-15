import QtQuick
import qs.elements

// Captures: what screenshots, recordings and screen sharing leave out (elements/CaptureChoices.qml)
CardList {
    id: cpp
    property var pill              // SettingsPill
    spacing: 0
    width: parent ? parent.width : 0
    Note { text: Language.t("settings.what_screenshots_recordings_and_screen_sharing") }
    Gap {}
    // one setting a row, on or off (the capture card has them as chips)
    FormRow {
        label: Language.t("bar.no_bar_in_captures")
        OnOff { name: Language.t("bar.no_bar_in_captures"); on: !Captures.bar; onTurned: v => Captures.setNoBar(v) }
    }
    FormRow {
        label: Language.t("bar.no_notifications_in_captures")
        OnOff { name: Language.t("bar.no_notifications_in_captures"); on: !Config.captureNotifications; onTurned: v => Captures.setNoNotifications(v) }
    }
    CaptureChoices { x: Theme.px(6); width: cpp.width - Theme.px(12); chips: false }
    Gap {}
    Note { text: Language.t("settings.a_count_in_before_a_screen") }
    FormRow {      // (the capture card has the same as chips: CountInChips)
        label: Language.t("settings.count_in")
        DropDown {
            host: pill; label: Language.t("settings.count_in"); navId: "captures-countin"
            options: [0, 3, 5, 10].concat([0, 3, 5, 10].includes(Captures.countIn) ? [] : [Captures.countIn])
                .map(n => [n, n ? Language.t("bar.s", { model_data: n }) : Language.t("bar.no_count_in")])
            value: Captures.countIn
            onChosen: v => Captures.setCountIn(v)
        }
    }
}
