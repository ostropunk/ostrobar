import QtQuick
import Quickshell
import qs.elements

// Bar: position, how cards open, the keyboard, the language, your config
CardList {
    property var pill              // SettingsPill
    property bool sureReset: false      // "Reset to defaults": a second click within a few seconds
    spacing: 0
    width: parent ? parent.width : 0
    // one setting a row (FormRow): a drop-down for one choice of several, OnOff for one you can leave out
    FormRow {   // where the bar's rows go (config.json "barEdge"); an edge's own rows stay where they are
        label: Language.t("settings.bar_position")
        DropDown {
            host: pill; label: Language.t("settings.bar_position"); navId: "bar-edge"
            options: [["top", Language.t("settings.top")], ["bottom", Language.t("settings.bottom")], ["left", Language.t("settings.left")], ["right", Language.t("settings.right")]]
            value: Config.barEdge
            onChosen: v => Config.setValue("barEdge", v)
        }
    }
    FormRow {   // a side bar's width (config.json "barWidth"): only for a side bar
        id: widthRow
        visible: Config.barEdge === "left" || Config.barEdge === "right"
        readonly property string now: Config.data.barWidth === "wide" ? "wide" : "compact"
        label: Language.t("settings.bar_width")
        DropDown {
            host: pill; label: Language.t("settings.bar_width"); navId: "bar-width"
            options: [["compact", Language.t("settings.compact")], ["wide", Language.t("settings.wide")]]
            value: widthRow.now
            onChosen: v => Config.setValue("barWidth", v)
        }
        Text {     // what that width holds
            height: Theme.control; verticalAlignment: Text.AlignVCenter
            text: widthRow.now === "wide" ? Language.t("settings.a_glyph_and_two_characters_or") : Language.t("settings.a_glyph_or_two_characters_a")
            color: Theme.textDim; font.family: Theme.font; font.pixelSize: Theme.fs("small")
        }
    }
    FormRow {   // config.json "hoverPeek": resting on a pill opens its card, or only a click does
        label: Language.t("settings.cards_open")
        DropDown {
            host: pill; label: Language.t("settings.cards_open"); navId: "bar-hover"
            options: [[true, Language.cap(Language.t("settings.on_hover"))], [false, Language.cap(Language.t("settings.on_click_only"))]]
            value: Config.hoverPeek
            onChosen: v => Config.setValue("hoverPeek", v)
        }
    }
    FormRow {   // what moving between the pills with the keyboard shows (config.json "keyboardPeek")
        label: Language.t("settings.keyboard_super_b")
        DropDown {
            host: pill; label: Language.t("settings.keyboard_super_b"); navId: "bar-keyboard"
            options: [[false, Language.cap(Language.t("settings.focus_ring"))], [true, Language.cap(Language.t("settings.peek_at_the_card"))]]
            value: Config.keyboardPeek
            onChosen: v => Config.setValue("keyboardPeek", v)
        }
    }
    FormRow {   // where it starts (config.json "keyboardStart"; the default's value takes the entry out)
        label: Language.t("settings.starts_at")
        DropDown {
            host: pill; label: Language.t("settings.starts_at"); navId: "bar-start"
            options: [["last", Language.cap(Language.t("settings.start.last"))], ["left", Language.cap(Language.t("settings.start.left"))], ["center", Language.cap(Language.t("settings.start.center"))], ["right", Language.cap(Language.t("settings.start.right"))]]
            value: Config.keyboardStart
            onChosen: v => Config.setValue("keyboardStart", v === "last" ? null : v)
        }
    }
    FormRow {   // config.json "keyboardVim": h / j / k / l as the arrows
        label: Language.t("settings.vim_keys_hjkl")
        OnOff { name: Language.t("settings.vim_keys_hjkl"); on: Config.keyboardVim; onTurned: v => { Config.setValue("keyboardVim", v); KeyMap.setVim(v) } }
    }
    FormRow {   // the bar's language: each by its own name ("Svenska"), from its file
        id: languageRow
        property var names: ({})
        Instantiator {
            model: Catalog.languages
            delegate: BarFile {
                required property string modelData
                path: Quickshell.shellPath(`languages/${modelData}.json`)
                blockLoading: false
                onLoaded: {
                    const spec = Config.parse(text(), {}, `languages/${modelData}.json`, this);
                    languageRow.names = Object.assign({}, languageRow.names, { [modelData]: spec.name ?? modelData });
                }
            }
        }
        label: Language.t("settings.language")
        DropDown {
            host: pill; label: Language.t("settings.language"); navId: "bar-language"
            options: Catalog.languages.map(c => [c, languageRow.names[c] ?? c])
            value: Language.lang
            onChosen: v => Config.setValue("language", v)
        }
    }
    FormRow {   // the config file: open it, or start over from the defaults (it's backed up first)
        id: configRow
        label: Language.t("settings.your_config")
        Chip {
            toggles: false      // an action: a screen reader doesn't say on/off
            text: Language.t("settings.open")
            accessibleName: Language.t("settings.your_config") + ": " + text
            onClicked: { pill.dismiss(); Config.openConfig() }
        }
        Chip {
            toggles: false      // an action: a screen reader doesn't say on/off
            text: sureReset ? Language.t("settings.sure_click_again") : Language.t("settings.reset_to_defaults")
            accessibleName: Language.t("settings.your_config") + ": " + text
            accent: Theme.warning
            selected: sureReset
            onClicked: {
                if (!sureReset) { sureReset = true; unsureReset.restart(); return }
                sureReset = false; Config.reset();
            }
        }
    }
    Timer { id: unsureReset; interval: 4000; onTriggered: sureReset = false }
}
