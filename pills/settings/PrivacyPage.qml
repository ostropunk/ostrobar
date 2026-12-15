import QtQuick
import Quickshell
import Quickshell.Services.UPower
import qs.elements

// Privacy: your home rounded when it's sent (config.json "roundHome"), where your places are kept,
// what the bar keeps about you (elements/Privacy.qml: the pills say) and forgetting all of it
CardList {
    id: pv
    property var pill              // SettingsPill
    spacing: Theme.space(1)
    width: parent ? parent.width : 0
    property bool asking: false             // "Forget everything" clicked once: asks before it does
    FormRow {
        label: Language.t("settings.your_home_sent_to_a_service")
        DropDown {
            host: pill; label: Language.t("settings.your_home_sent_to_a_service"); navId: "privacy-home"
            options: [[false, Language.t("settings.exactly")], [true, Language.t("settings.to_about_200_m")]]
            value: Config.data.roundHome === true
            onChosen: v => Config.setValue("roundHome", v ? true : null)
        }
    }
    Note { text: Language.t("settings.routes_and_place_searches_from_your") }
    // the bar's place: its own, or your home (config "location": "home": one keyring read, not two)
    FormRow {
        visible: Location.home !== null || Location.atHome
        label: Language.t("settings.the_bar_s_place")
        DropDown {
            host: pill; label: Language.t("settings.the_bar_s_place"); navId: "privacy-place"
            options: [[false, Language.t("settings.a_place_of_its_own")], [true, Language.t("settings.your_home")]]
            value: Location.atHome
            onChosen: v => Location.setAtHome(v)
        }
    }
    Note {      // (a computer without a battery likely stays put)
        visible: Location.home !== null && !Location.atHome
                 && !UPower.devices.values.some(d => d.isLaptopBattery && d.isPresent)
        text: Language.t("settings.this_computer_has_no_battery_so")
    }
    Note {   // (none of yours set: nothing to say)
        visible: ["location", "home"].some(k => Config.own[k] !== undefined && Config.own[k] !== null)
        text: Config.data.location === "keyring" || Config.data.home === "keyring"
            ? Language.t("settings.your_places_are_kept_in_the")
            : Language.t("settings.your_places_are_kept_in_config")
    }
    Gap {}
    Label { leftPadding: Theme.space(2); height: Theme.px(22); text: Language.t("settings.what_the_bar_keeps_about_you") }
    Repeater {
        model: Privacy.list
        Note { required property var modelData; text: "•  " + modelData.what }
    }
    Note { text: Language.t("settings.your_settings_alarms_accounts_and_passwords") }
    CardRow {
        leftPadding: Theme.space(1.5)
        spacing: Theme.space(1.5)
        Chip {      // (the keyboard goes on to the question's answer, and back here from "keep it")
            id: forgetChip
            visible: !pv.asking
            text: Theme.icon("trash") + "  " + Language.t("settings.forget_everything")
            accessibleName: Language.t("settings.forget_everything_the_bar_keeps_about")
            toggles: false
            onClicked: { pv.asking = true; pill.navBackTo(yesChip, "privacy-yes") }
        }
        Chip {
            id: yesChip
            visible: pv.asking
            text: Theme.icon("trash") + "  " + Language.t("settings.yes_forget_it")
            accessibleName: Language.t("settings.yes_forget_everything_it_can_t")
            toggles: false
            accent: Theme.urgent
            selected: true
            onClicked: { pv.asking = false; Privacy.forgetAll() }
        }
        Chip {
            visible: pv.asking
            text: Language.t("settings.keep_it")
            toggles: false
            onClicked: { pv.asking = false; pill.navBackTo(forgetChip, "privacy-forget") }
        }
    }
    Note { visible: pv.asking; text: Language.t("settings.it_can_t_be_undone") }
    Gap {}
    Identity { id: identity }
    Note { text: Language.t("settings.what_the_bar_sends_and_to") }
    CardRow {
        leftPadding: Theme.space(1.5)
        Chip {
            text: Language.t("settings.read_the_privacy_page")
            toggles: false
            // the page here, else (a slim install leaves docs/ out: nothing opened) on the project's site
            onClicked: Quickshell.execDetached(["sh", "-c", '[ -f "$1" ] && exec xdg-open "$1"; [ -n "$2" ] && exec xdg-open "$2"',
                "sh", Quickshell.shellPath("docs/reference/privacy.md"),
                identity.projectPage ? identity.projectPage + "/blob/main/docs/reference/privacy.md" : ""])
        }
    }
}
