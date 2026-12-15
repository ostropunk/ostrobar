import QtQuick
import qs.elements

// Units (config.json "units")
CardList {
    property var pill              // SettingsPill
    spacing: 0
    width: parent ? parent.width : 0
    FormRow {
        label: Language.t("settings.temperature")
        Choices {
            host: pill
            label: Language.t("settings.temperature")
            group: "units"; key: "temperature"
            language: Language.locale.measurementSystem === Locale.ImperialUSSystem ? "fahrenheit" : "celsius"
            choices: [["celsius", Language.t("settings.celsius_c")],
                      ["fahrenheit", Language.t("settings.fahrenheit_f")]]
        }
    }
    Gap {}
    Note { text: "* " + Language.t("settings.the_default_for_the_chosen_language") }
    Note { text: Language.t("settings.a_pill_can_have_its_own") }
}
